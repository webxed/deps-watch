//! The embedded agent skill: `deps-watch skill` prints a `SKILL.md` an agent
//! can adopt, so the command line is usable without an MCP client. The document
//! is compiled into the binary, which keeps it in lockstep with the shipped
//! version — there is nothing extra to install.

/// The skill document, embedded at build time.
pub const SKILL: &str = include_str!("../skill/SKILL.md");

/// Print the embedded skill document to stdout.
///
/// Line endings are normalised to `\n` so a CRLF checkout of the source tree
/// cannot leak `\r` into the output.
pub fn print() {
    print!("{}", SKILL.replace("\r\n", "\n"));
}
