//! MCP protocol handlers and tool implementations.
//!
//! This module provides the Model Context Protocol (MCP) server implementation,
//! exposing memory operations as tools to AI agents.
//!
//! # Architecture
//!
//! The MCP module is organized into several submodules:
//!
//! - `params`: Parameter structures for tool calls
//! - `parsers`: Utility functions for parsing and validation
//! - `handlers`: Individual tool handler implementations
//! - `error`: Error conversion utilities
//! - `resources`: MCP resource catalog and URI helpers for app sessions

pub use handlers::*;
pub use params::*;
pub use response::{AppCommandResult, OpenAppResult, recall_payload};

pub(crate) mod access;
mod error;
pub mod handlers;
pub(crate) mod method;
mod params;
mod parsers;
pub(crate) mod resources;
pub(crate) mod response;
pub(crate) mod session;
mod skills;

#[cfg(feature = "streamable-http")]
pub(crate) use error::DurableToolError;
#[cfg(feature = "streamable-http")]
pub(crate) use error::execution_error_result;
pub use error::{ToolFailure, mcp_error};
