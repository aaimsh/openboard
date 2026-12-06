//! `ob`: read and change OpenBoard Online work items from a shell or an agent, as the person whose
//! API token it uses. [`agent`] has the tools (the Mac app's `openboard` command's, against the
//! server), [`mcp`] serves them over MCP, [`command`] turns command lines into tool calls,
//! [`config`] keeps the sign-in, and [`cli`] runs them.
pub mod agent;
pub mod cli;
pub mod command;
pub mod config;
pub mod mcp;
