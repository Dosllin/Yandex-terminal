# Build ECHO on Windows x64

Use a recent stable Rust MSVC toolchain with edition 2024 support, Visual Studio Build Tools with Desktop development with C++, Windows SDK, and Python 3.12. Run these commands in PowerShell at the repository root.

```powershell
py -3.12 -m venv .venv
$env:YM_PYTHON = (Resolve-Path .venv\Scripts\python.exe).Path
& $env:YM_PYTHON -m pip install -r requirements.txt
& $env:YM_PYTHON tests/test_yandex.py
cargo test --locked
cargo build --release --locked --bin echo
.\target\release\echo.exe
```

The Python adapter is embedded in the binary. Recompile after editing `src/core/ytm/bridge.py`. Use the same YM_PYTHON setting for later launches or place a compatible Python runtime next to the executable.

## Package the Windows installer

For version 4.0.0 use the embedded Python runtime and third-party notices from the [matching portable release](https://github.com/Dosllin/Yandex-terminal/releases/download/v4.0.0/ECHO-4.0.0-Windows-x64.zip). Extract its contents to a fresh staging directory named `stage` directly under the working directory. Check that `stage\runtime\python.exe` exists. The script compiles an uninstaller into this staging directory using the .NET Framework C# compiler, then embeds the player and runtime in the installer.

```powershell
Copy-Item target\release\echo.exe stage\ECHO.exe
Copy-Item assets\app.ico stage\ECHO.ico
Copy-Item docs\manual.md stage\README.md
Copy-Item LICENSE stage\LICENSE
Copy-Item setup\ECHO-updates.json stage\ECHO-updates.json
.\setup\Build.ps1 -Portable .\stage -Output "$PWD\ECHO-4.0.0-Setup.exe"
```

Use a dedicated staging directory. Its entire runtime is bundled. Never package personal account data or caches. Update notices for any changed dependencies. Fork maintainers should configure their own release repository and numeric repository ID in `setup/ECHO-updates.json` before distributing builds.

For extraction testing use `--test-extract` with a **new** directory. This does not register the application in Windows.

```powershell
$dest = Join-Path $PWD ([guid]::NewGuid().ToString('N'))
$p = Start-Process .\ECHO-4.0.0-Setup.exe -ArgumentList @('--test-extract', ('"{0}"' -f $dest)) -PassThru -Wait -WindowStyle Hidden
if ($p.ExitCode -ne 0) { throw "Extraction failed ($($p.ExitCode))" }
```
