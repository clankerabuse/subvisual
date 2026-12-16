@echo off
setlocal
rem Keep the caller's working directory so relative video paths work.
cargo run --quiet --locked --release --manifest-path "%~dp0Cargo.toml" --bin illusion -- %*
exit /b %errorlevel%
