use carelink_types::{
    EligibilityStatus, EscalationAction, EscalationPolicyRule, PreAuthDecisionType, PremiumStatus,
    RuleDefinition, RuleTraceStep, ServiceCategory, Urgency,
};
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct PreAuthEvalContext {
    pub plan_code: String,
    pub service_category: ServiceCategory,
    pub urgency: Urgency,
    pub eligibility_status: EligibilityStatus,
    pub premium_status: PremiumStatus,
    pub network_hospital: bool,
    pub cashless_allowed: bool,
    pub estimated_amount_minor: i64,
    pub balance_minor: i64,
    pub risk_score: f64,
    pub auto_limit_minor: i64,
    pub risk_score_max: f64,
    pub emergency_flag: bool,
    pub waiting_period_active: bool,
}

#[derive(Debug, Clone)]
pub struct PreAuthEvalOutcome {
    pub decision: PreAuthDecisionType,
    pub validity_hours: u32,
    pub matched_rule_id: Option<String>,
    pub trace: Vec<RuleTraceStep>,
    pub reason_codes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum FieldVal {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
}

impl FieldVal {
    fn display(&self) -> String {
        match self {
            Self::Str(s) => s.clone(),
            Self::Int(i) => i.to_string(),
            Self::Float(f) => format!("{f:.2}"),
            Self::Bool(b) => b.to_string(),
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Int(i) => Some(*i as f64),
            Self::Float(f) => Some(*f),
            _ => None,
        }
    }
}

/// Deterministically evaluates a list of active pre-auth rules in priority order.
/// Produces a full step-by-step trace explaining every condition that passed or failed.
pub fn evaluate_preauth_rules(
    rules: &[(String, RuleDefinition)],
    ctx: &PreAuthEvalContext,
) -> PreAuthEvalOutcome {
    let mut trace = Vec::new();
    let mut reason_codes = Vec::new();

    for (rule_id, def) in rules {
        if !def.applies_to.plans.is_empty()
            && !def
                .applies_to
                .plans
                .iter()
                .any(|p| p.eq_ignore_ascii_case(&ctx.plan_code) || p == "*")
        {
            continue;
        }
        if !def.applies_to.service_category.is_empty()
            && !def.applies_to.service_category.iter().any(|c| {
                c.eq_ignore_ascii_case(ctx.service_category.as_str()) || c == "*"
            })
        {
            continue;
        }

        let mut all_passed = true;
        for expr in &def.conditions {
            let (passed, actual, expected) = eval_expression(expr, ctx);
            if !passed {
                all_passed = false;
                reason_codes.push(reason_code_for_expr(expr));
            }
            trace.push(RuleTraceStep {
                rule_id: rule_id.clone(),
                label: expr.clone(),
                passed,
                actual,
                expected,
            });
        }

        if all_passed {
            return PreAuthEvalOutcome {
                decision: def.outcome.decision,
                validity_hours: def.outcome.validity_hours.unwrap_or(72),
                matched_rule_id: Some(rule_id.clone()),
                trace,
                reason_codes,
            };
        } else {
            let fallback = def
                .outcome
                .else_decision
                .unwrap_or(PreAuthDecisionType::NeedsReview);
            return PreAuthEvalOutcome {
                decision: fallback,
                validity_hours: def.outcome.validity_hours.unwrap_or(24),
                matched_rule_id: Some(rule_id.clone()),
                trace,
                reason_codes,
            };
        }
    }

    // Default deterministic baseline policy when no custom rule matched.
    let checks: [(&str, bool, String, String, &str); 6] = [
        (
            "Policy eligibility active",
            ctx.eligibility_status == EligibilityStatus::Active,
            ctx.eligibility_status.as_str().to_string(),
            "ACTIVE".to_string(),
            "POLICY_NOT_ACTIVE",
        ),
        (
            "Premium paid",
            ctx.premium_status == PremiumStatus::Paid,
            ctx.premium_status.as_str().to_string(),
            "PAID".to_string(),
            "PREMIUM_NOT_PAID",
        ),
        (
            "In-network hospital",
            ctx.network_hospital && ctx.cashless_allowed,
            format!("network={}, cashless={}", ctx.network_hospital, ctx.cashless_allowed),
            "true".to_string(),
            "OUT_OF_NETWORK",
        ),
        (
            "Within remaining sum insured",
            ctx.estimated_amount_minor <= ctx.balance_minor,
            ctx.estimated_amount_minor.to_string(),
            format!("<= {}", ctx.balance_minor),
            "EXCEEDS_BALANCE",
        ),
        (
            "Within auto-approval limit",
            ctx.estimated_amount_minor <= ctx.auto_limit_minor,
            ctx.estimated_amount_minor.to_string(),
            format!("<= {}", ctx.auto_limit_minor),
            "ABOVE_AUTO_LIMIT",
        ),
        (
            "Risk score within threshold",
            ctx.risk_score <= ctx.risk_score_max,
            format!("{:.2}", ctx.risk_score),
            format!("<= {:.2}", ctx.risk_score_max),
            "HIGH_RISK_SCORE",
        ),
    ];

    let mut all_ok = true;
    for (label, passed, actual, expected, code) in checks {
        if !passed {
            all_ok = false;
            reason_codes.push(code.to_string());
        }
        trace.push(RuleTraceStep {
            rule_id: "default_baseline".to_string(),
            label: label.to_string(),
            passed,
            actual: Some(actual),
            expected: Some(expected),
        });
    }

    let decision = if all_ok && !ctx.waiting_period_active {
        PreAuthDecisionType::Approved
    } else if matches!(
        ctx.eligibility_status,
        EligibilityStatus::Lapsed | EligibilityStatus::Inactive | EligibilityStatus::NotFound
    ) {
        PreAuthDecisionType::Rejected
    } else {
        if ctx.waiting_period_active {
            reason_codes.push("WAITING_PERIOD_ACTIVE".to_string());
        }
        PreAuthDecisionType::NeedsReview
    };

    PreAuthEvalOutcome {
        decision,
        validity_hours: if decision == PreAuthDecisionType::Approved {
            72
        } else {
            24
        },
        matched_rule_id: Some("default_baseline".to_string()),
        trace,
        reason_codes,
    }
}

fn eval_expression(expr: &str, ctx: &PreAuthEvalContext) -> (bool, Option<String>, Option<String>) {
    let ops = ["==", "!=", "<=", ">=", "<", ">"];
    let mut found = None;
    for op in ops {
        if let Some(idx) = expr.find(op) {
            let lhs = expr[..idx].trim();
            let rhs = expr[idx + op.len()..].trim();
            found = Some((lhs, op, rhs));
            break;
        }
    }
    let Some((lhs, op, rhs)) = found else {
        return (false, None, Some("valid expression".to_string()));
    };
    let Some(left_val) = resolve_token(lhs, ctx) else {
        return (false, Some("unknown".to_string()), Some(rhs.to_string()));
    };
    let Some(right_val) = resolve_token(rhs, ctx) else {
        return (false, Some(left_val.display()), Some(rhs.to_string()));
    };

    let passed = compare_vals(&left_val, op, &right_val);
    (
        passed,
        Some(left_val.display()),
        Some(format!("{op} {}", right_val.display())),
    )
}

fn resolve_token(tok: &str, ctx: &PreAuthEvalContext) -> Option<FieldVal> {
    let t = tok.trim();
    if (t.starts_with('\'') && t.ends_with('\'')) || (t.starts_with('"') && t.ends_with('"')) {
        if t.len() >= 2 {
            return Some(FieldVal::Str(t[1..t.len() - 1].to_string()));
        }
    }
    if t.eq_ignore_ascii_case("true") {
        return Some(FieldVal::Bool(true));
    }
    if t.eq_ignore_ascii_case("false") {
        return Some(FieldVal::Bool(false));
    }
    if let Ok(i) = t.parse::<i64>() {
        return Some(FieldVal::Int(i));
    }
    if let Ok(f) = t.parse::<f64>() {
        return Some(FieldVal::Float(f));
    }
    match t {
        "eligibility.status" => Some(FieldVal::Str(ctx.eligibility_status.as_str().to_string())),
        "eligibility.premium_status" => {
            Some(FieldVal::Str(ctx.premium_status.as_str().to_string()))
        }
        "eligibility.balance_minor" | "coverage.balance_minor" => {
            Some(FieldVal::Int(ctx.balance_minor))
        }
        "hospital.network" => Some(FieldVal::Bool(ctx.network_hospital)),
        "hospital.cashless" => Some(FieldVal::Bool(ctx.cashless_allowed)),
        "request.estimated_amount_minor" => Some(FieldVal::Int(ctx.estimated_amount_minor)),
        "request.urgency" => Some(FieldVal::Str(ctx.urgency.as_str().to_string())),
        "request.service_category" => {
            Some(FieldVal::Str(ctx.service_category.as_str().to_string()))
        }
        "request.emergency_flag" => Some(FieldVal::Bool(ctx.emergency_flag)),
        "plan.code" => Some(FieldVal::Str(ctx.plan_code.clone())),
        "thresholds.auto_limit" => Some(FieldVal::Int(ctx.auto_limit_minor)),
        "thresholds.risk_score_max" => Some(FieldVal::Float(ctx.risk_score_max)),
        "risk.score" => Some(FieldVal::Float(ctx.risk_score)),
        "waiting_period.active" => Some(FieldVal::Bool(ctx.waiting_period_active)),
        _ => None,
    }
}

fn compare_vals(lhs: &FieldVal, op: &str, rhs: &FieldVal) -> bool {
    if let (Some(a), Some(b)) = (lhs.as_f64(), rhs.as_f64()) {
        return match op {
            "==" => (a - b).abs() < 1e-9,
            "!=" => (a - b).abs() >= 1e-9,
            "<" => a < b,
            "<=" => a <= b,
            ">" => a > b,
            ">=" => a >= b,
            _ => false,
        };
    }
    match (lhs, rhs, op) {
        (FieldVal::Str(a), FieldVal::Str(b), "==") => a.eq_ignore_ascii_case(b),
        (FieldVal::Str(a), FieldVal::Str(b), "!=") => !a.eq_ignore_ascii_case(b),
        (FieldVal::Bool(a), FieldVal::Bool(b), "==") => a == b,
        (FieldVal::Bool(a), FieldVal::Bool(b), "!=") => a != b,
        _ => false,
    }
}

fn reason_code_for_expr(expr: &str) -> String {
    if expr.contains("auto_limit") || expr.contains("estimated_amount") {
        "ABOVE_AUTO_LIMIT".to_string()
    } else if expr.contains("risk.score") {
        "HIGH_RISK_SCORE".to_string()
    } else if expr.contains("premium_status") {
        "PREMIUM_NOT_PAID".to_string()
    } else if expr.contains("eligibility.status") {
        "POLICY_NOT_ACTIVE".to_string()
    } else if expr.contains("hospital.network") {
        "OUT_OF_NETWORK".to_string()
    } else {
        "RULE_CONDITION_UNMET".to_string()
    }
}

/// Evaluates hospital escalation policy rules (Backend Schema Section 8) against a flat JSON context.
pub fn match_escalation_rule<'a>(
    rules: &'a [EscalationPolicyRule],
    facts: &Value,
) -> Option<&'a EscalationAction> {
    for rule in rules {
        let matched = rule.when.all.iter().all(|cond| {
            let Some(actual) = lookup_dot_path(facts, &cond.field) else {
                return false;
            };
            compare_json(actual, &cond.op, &cond.value)
        });
        if matched {
            return Some(&rule.action);
        }
    }
    None
}

fn lookup_dot_path<'a>(val: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = val;
    for part in path.split('.') {
        cur = cur.get(part)?;
    }
    Some(cur)
}

fn compare_json(lhs: &Value, op: &str, rhs: &Value) -> bool {
    if let (Some(a), Some(b)) = (lhs.as_f64(), rhs.as_f64()) {
        return match op {
            "==" => (a - b).abs() < 1e-9,
            "!=" => (a - b).abs() >= 1e-9,
            "<" => a < b,
            "<=" => a <= b,
            ">" => a > b,
            ">=" => a >= b,
            _ => false,
        };
    }
    match op {
        "==" => lhs == rhs,
        "!=" => lhs != rhs,
        "in" => rhs.as_array().is_some_and(|arr| arr.contains(lhs)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use carelink_types::{RuleAppliesTo, RuleOutcome};

    fn sample_rule() -> (String, RuleDefinition) {
        (
            "auto_approve_standard".to_string(),
            RuleDefinition {
                rule_id: Some("auto_approve_standard".to_string()),
                applies_to: RuleAppliesTo {
                    plans: vec!["GOLD".into(), "SILVER".into()],
                    service_category: vec!["INPATIENT".into()],
                },
                conditions: vec![
                    "eligibility.status == 'ACTIVE'".into(),
                    "eligibility.premium_status == 'PAID'".into(),
                    "hospital.network == true".into(),
                    "request.estimated_amount_minor <= thresholds.auto_limit".into(),
                    "risk.score < 0.30".into(),
                ],
                outcome: RuleOutcome {
                    decision: PreAuthDecisionType::Approved,
                    validity_hours: Some(72),
                    else_decision: Some(PreAuthDecisionType::NeedsReview),
                },
            },
        )
    }

    fn base_ctx() -> PreAuthEvalContext {
        PreAuthEvalContext {
            plan_code: "GOLD".into(),
            service_category: ServiceCategory::Inpatient,
            urgency: Urgency::Emergency,
            eligibility_status: EligibilityStatus::Active,
            premium_status: PremiumStatus::Paid,
            network_hospital: true,
            cashless_allowed: true,
            estimated_amount_minor: 15_000_000,
            balance_minor: 45_000_000,
            risk_score: 0.12,
            auto_limit_minor: 25_000_000,
            risk_score_max: 0.30,
            emergency_flag: true,
            waiting_period_active: false,
        }
    }

    #[test]
    fn approves_when_all_conditions_pass() {
        let out = evaluate_preauth_rules(&[sample_rule()], &base_ctx());
        assert_eq!(out.decision, PreAuthDecisionType::Approved);
        assert_eq!(out.validity_hours, 72);
        assert_eq!(out.trace.len(), 5);
        assert!(out.trace.iter().all(|s| s.passed));
    }

    #[test]
    fn routes_to_review_when_above_auto_limit() {
        let mut ctx = base_ctx();
        ctx.estimated_amount_minor = 32_000_000;
        let out = evaluate_preauth_rules(&[sample_rule()], &ctx);
        assert_eq!(out.decision, PreAuthDecisionType::NeedsReview);
        assert!(out.reason_codes.iter().any(|r| r == "ABOVE_AUTO_LIMIT"));
    }
}
