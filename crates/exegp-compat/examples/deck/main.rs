fn main() -> std::process::ExitCode {
    match saito_gp_editor::run_standalone() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
