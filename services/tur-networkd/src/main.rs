// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The `tur-networkd` program.

use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(tur_networkd::cli::run(std::env::args_os()))
}
