//! Windows: the C++ runtime (`vcruntime140.dll`) goes inside the relay, as it
//! does inside `astra.exe` (tauri-build), so the relay runs on a PC without
//! the Visual C++ Redistributable. The Universal CRT is part of Windows.
fn main() {
    static_vcruntime::metabuild();
}
