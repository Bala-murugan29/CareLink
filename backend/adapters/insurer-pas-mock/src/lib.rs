//! Deterministic mock Policy Administration System (PAS) adapter for local development and tests.
//!
//! Scenarios (select by policy number):
//! - `POL123456789` (or `POL-ACTIVE-*`): Active Gold plan, paid premium, Rs 4,50,000 balance of Rs 5,00,000
//! - `POL-GRACE-001` (or `POL-GRACE-*`): Active Silver plan in grace period (premium `GRACE`)
//! - `POL-LAPSED-001` (or `POL-LAPSED-*`): Lapsed policy, overdue premium
//! - `POL-PENDING-001`: Pending underwriting approval
//! - `POL-HIGH-001`: Active Platinum plan with Rs 15,00,000 sum insured (use for high-value pre-auth)
//! - `POL-WAIT-001`: Active policy with active pre-existing disease waiting period
//! - `POL-MISMATCH-001`: Active policy belonging to a different holder name/DOB (triggers `IDENTITY_MISMATCH`)
//! - `POL-NOTFOUND-*`: Returns `AdapterError::NotFound`
//! - `POL-DOWN-*`: Returns `AdapterError::Unavailable`

use async_trait::async_trait;
use carelink_core::{
    AdapterError, CoverageContext, CoverageRecord, InsurerAdapter, PolicyQuery, PolicyRecord,
    PremiumRecord,
};
use carelink_types::{normalize_identifier, PremiumStatus};
use chrono::{Duration, NaiveDate, Utc};

#[derive(Debug, Default, Clone)]
pub struct MockPasAdapter;

impl MockPasAdapter {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl InsurerAdapter for MockPasAdapter {
    async fn lookup_policy(&self, query: &PolicyQuery) -> Result<PolicyRecord, AdapterError> {
        let raw_num = query
            .policy_number
            .as_deref()
            .or(query.member_id.as_deref())
            .or(query.national_health_id.as_deref())
            .unwrap_or("");
        let norm = normalize_identifier(raw_num);
        if norm.is_empty() || norm.starts_with("POL-NOTFOUND") || norm.starts_with("POLNOTFOUND") {
            return Err(AdapterError::NotFound);
        }
        if norm.starts_with("POL-DOWN") || norm.starts_with("POLDOWN") {
            return Err(AdapterError::Unavailable(
                "Simulated PAS upstream timeout".to_string(),
            ));
        }

        let today = Utc::now().date_naive();
        let valid_from = today - Duration::days(180);
        let valid_to = today + Duration::days(185);

        let record = if norm == "POL-MISMATCH-001" || norm == "POLMISMATCH001" {
            PolicyRecord {
                policy_id: "mock-pol-mismatch-001".into(),
                policy_number: raw_num.trim().to_ascii_uppercase(),
                member_id: Some("MEM-9009".into()),
                plan_code: "GOLD".into(),
                plan_name: "CareShield Gold".into(),
                holder_name: "Different Holder".into(),
                holder_dob: NaiveDate::from_ymd_opt(1970, 1, 15).unwrap_or(today),
                phone_last4: Some("9999".into()),
                status: "ACTIVE".into(),
                valid_from,
                valid_to,
                sum_insured_minor: 50_000_000,
                grace_period_days: 30,
                waiting_period_flags: vec![],
                room_rent_limit_minor: Some(500_000),
                copay_percent: 10,
            }
        } else if norm.starts_with("POL-GRACE") || norm.starts_with("POLGRACE") {
            PolicyRecord {
                policy_id: format!("mock-grace-{norm}"),
                policy_number: raw_num.trim().to_ascii_uppercase(),
                member_id: Some("MEM-2002".into()),
                plan_code: "SILVER".into(),
                plan_name: "CareShield Silver".into(),
                holder_name: query.patient_name.clone(),
                holder_dob: query.date_of_birth,
                phone_last4: query.phone_last4.clone(),
                status: "ACTIVE".into(),
                valid_from,
                valid_to,
                sum_insured_minor: 30_000_000,
                grace_period_days: 30,
                waiting_period_flags: vec![],
                room_rent_limit_minor: Some(300_000),
                copay_percent: 15,
            }
        } else if norm.starts_with("POL-LAPSED") || norm.starts_with("POLLAPSED") {
            PolicyRecord {
                policy_id: format!("mock-lapsed-{norm}"),
                policy_number: raw_num.trim().to_ascii_uppercase(),
                member_id: Some("MEM-3003".into()),
                plan_code: "SILVER".into(),
                plan_name: "CareShield Silver".into(),
                holder_name: query.patient_name.clone(),
                holder_dob: query.date_of_birth,
                phone_last4: query.phone_last4.clone(),
                status: "LAPSED".into(),
                valid_from: today - Duration::days(420),
                valid_to: today - Duration::days(55),
                sum_insured_minor: 30_000_000,
                grace_period_days: 30,
                waiting_period_flags: vec![],
                room_rent_limit_minor: Some(300_000),
                copay_percent: 20,
            }
        } else if norm.starts_with("POL-PENDING") || norm.starts_with("POLPENDING") {
            PolicyRecord {
                policy_id: format!("mock-pending-{norm}"),
                policy_number: raw_num.trim().to_ascii_uppercase(),
                member_id: Some("MEM-4004".into()),
                plan_code: "GOLD".into(),
                plan_name: "CareShield Gold".into(),
                holder_name: query.patient_name.clone(),
                holder_dob: query.date_of_birth,
                phone_last4: query.phone_last4.clone(),
                status: "PENDING_APPROVAL".into(),
                valid_from: today,
                valid_to: today + Duration::days(365),
                sum_insured_minor: 50_000_000,
                grace_period_days: 30,
                waiting_period_flags: vec!["INITIAL_30_DAYS".into()],
                room_rent_limit_minor: Some(500_000),
                copay_percent: 10,
            }
        } else if norm.starts_with("POL-HIGH") || norm.starts_with("POLHIGH") {
            PolicyRecord {
                policy_id: format!("mock-high-{norm}"),
                policy_number: raw_num.trim().to_ascii_uppercase(),
                member_id: Some("MEM-5005".into()),
                plan_code: "PLATINUM".into(),
                plan_name: "CareShield Platinum".into(),
                holder_name: query.patient_name.clone(),
                holder_dob: query.date_of_birth,
                phone_last4: query.phone_last4.clone(),
                status: "ACTIVE".into(),
                valid_from,
                valid_to,
                sum_insured_minor: 150_000_000,
                grace_period_days: 30,
                waiting_period_flags: vec![],
                room_rent_limit_minor: None,
                copay_percent: 0,
            }
        } else if norm.starts_with("POL-WAIT") || norm.starts_with("POLWAIT") {
            PolicyRecord {
                policy_id: format!("mock-wait-{norm}"),
                policy_number: raw_num.trim().to_ascii_uppercase(),
                member_id: Some("MEM-6006".into()),
                plan_code: "GOLD".into(),
                plan_name: "CareShield Gold".into(),
                holder_name: query.patient_name.clone(),
                holder_dob: query.date_of_birth,
                phone_last4: query.phone_last4.clone(),
                status: "ACTIVE".into(),
                valid_from: today - Duration::days(15),
                valid_to: today + Duration::days(350),
                sum_insured_minor: 50_000_000,
                grace_period_days: 30,
                waiting_period_flags: vec!["PRE_EXISTING_ACTIVE".into(), "INITIAL_30_DAYS".into()],
                room_rent_limit_minor: Some(500_000),
                copay_percent: 10,
            }
        } else if norm == "POL123456789" || norm.starts_with("POL-ACTIVE") || norm.starts_with("POLACTIVE") {
            PolicyRecord {
                policy_id: format!("mock-active-{norm}"),
                policy_number: raw_num.trim().to_ascii_uppercase(),
                member_id: Some("MEM-1001".into()),
                plan_code: "GOLD".into(),
                plan_name: "CareShield Gold".into(),
                holder_name: query.patient_name.clone(),
                holder_dob: query.date_of_birth,
                phone_last4: query.phone_last4.clone(),
                status: "ACTIVE".into(),
                valid_from,
                valid_to,
                sum_insured_minor: 50_000_000,
                grace_period_days: 30,
                waiting_period_flags: vec![],
                room_rent_limit_minor: Some(500_000),
                copay_percent: 10,
            }
        } else {
            return Err(AdapterError::NotFound);
        };

        Ok(record)
    }

    async fn premium_status(&self, policy_id: &str) -> Result<PremiumRecord, AdapterError> {
        let today = Utc::now().date_naive();
        if policy_id.contains("grace") {
            Ok(PremiumRecord {
                status: PremiumStatus::Grace,
                paid_until: Some(today - Duration::days(10)),
                due_date: Some(today + Duration::days(20)),
                amount_due_minor: 1_850_000,
            })
        } else if policy_id.contains("lapsed") {
            Ok(PremiumRecord {
                status: PremiumStatus::Overdue,
                paid_until: Some(today - Duration::days(55)),
                due_date: Some(today - Duration::days(25)),
                amount_due_minor: 1_850_000,
            })
        } else if policy_id.contains("pending") {
            Ok(PremiumRecord {
                status: PremiumStatus::Due,
                paid_until: None,
                due_date: Some(today + Duration::days(7)),
                amount_due_minor: 2_400_000,
            })
        } else {
            Ok(PremiumRecord {
                status: PremiumStatus::Paid,
                paid_until: Some(today + Duration::days(185)),
                due_date: None,
                amount_due_minor: 0,
            })
        }
    }

    async fn coverage(
        &self,
        policy_id: &str,
        _ctx: &CoverageContext,
    ) -> Result<CoverageRecord, AdapterError> {
        if policy_id.contains("high") {
            Ok(CoverageRecord {
                sum_insured_minor: 150_000_000,
                utilised_minor: 0,
                blocked_minor: 0,
                balance_minor: 150_000_000,
                room_rent_limit_minor: None,
                copay_percent: 0,
                exclusions_hit: vec![],
                waiting_period_flags: vec![],
            })
        } else if policy_id.contains("grace") || policy_id.contains("lapsed") {
            Ok(CoverageRecord {
                sum_insured_minor: 30_000_000,
                utilised_minor: 5_000_000,
                blocked_minor: 0,
                balance_minor: 25_000_000,
                room_rent_limit_minor: Some(300_000),
                copay_percent: 15,
                exclusions_hit: vec![],
                waiting_period_flags: vec![],
            })
        } else if policy_id.contains("wait") {
            Ok(CoverageRecord {
                sum_insured_minor: 50_000_000,
                utilised_minor: 0,
                blocked_minor: 0,
                balance_minor: 50_000_000,
                room_rent_limit_minor: Some(500_000),
                copay_percent: 10,
                exclusions_hit: vec![],
                waiting_period_flags: vec!["PRE_EXISTING_ACTIVE".into(), "INITIAL_30_DAYS".into()],
            })
        } else {
            Ok(CoverageRecord {
                sum_insured_minor: 50_000_000,
                utilised_minor: 5_000_000,
                blocked_minor: 0,
                balance_minor: 45_000_000,
                room_rent_limit_minor: Some(500_000),
                copay_percent: 10,
                exclusions_hit: vec![],
                waiting_period_flags: vec![],
            })
        }
    }
}
