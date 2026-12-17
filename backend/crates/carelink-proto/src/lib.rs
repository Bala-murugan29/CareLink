//! Generated gRPC and Protobuf contracts for the CareLink Agents A2A protocol (`carelink.a2a.v1`).

pub mod a2a_v1 {
    tonic::include_proto!("carelink.a2a.v1");
}

pub use a2a_v1::{
    hospital_agent_client::HospitalAgentClient,
    hospital_agent_server::{HospitalAgent, HospitalAgentServer},
    insurance_agent_client::InsuranceAgentClient,
    insurance_agent_server::{InsuranceAgent, InsuranceAgentServer},
    Envelope, MessageType,
};

pub const CURRENT_SCHEMA_VERSION: &str = "1.0";
