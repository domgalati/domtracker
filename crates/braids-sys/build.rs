use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let vendor_dir = manifest_dir.join("vendor");
    let target = env::var("TARGET").unwrap_or_default();

    let host = env::var("HOST").unwrap_or_default();
    assert!(
        !target.ends_with("msvc"),
        "DomTracker builds with MinGW on Windows: \
         cargo build --release --target x86_64-pc-windows-gnu"
    );

    // Cross-compilers carry their target's name; native tools don't
    let prefix = if target == "aarch64-unknown-linux-gnu" && host != target {
        "aarch64-linux-gnu-"
    } else if target == "x86_64-pc-windows-gnu" && !host.contains("windows") {
        "x86_64-w64-mingw32-"
    } else {
        ""
    };
    println!("cargo:rerun-if-env-changed=CXX");
    println!("cargo:rerun-if-env-changed=AR");
    let cxx = env::var("CXX").unwrap_or_else(|_| format!("{prefix}g++"));
    let ar = env::var("AR").unwrap_or_else(|_| format!("{prefix}ar"));

    let sources = [
        "vendor/braids/analog_oscillator.cpp",
        "vendor/braids/digital_oscillator.cpp",
        "vendor/braids/host_rate.cpp",
        "vendor/braids/macro_oscillator.cpp",
        "vendor/braids/resources.cpp",
        "vendor/stmlib/utils/random.cpp",
        "src/wrapper.cpp",
        "vendor/rings/dsp/resonator.cpp",
        "vendor/rings/dsp/string.cpp",
        "vendor/rings/resources.cpp",
        "vendor/stmlib/dsp/units.cpp",
        "src/rings_wrapper.cpp",
    ];

    // Apple's compiler builds for either kind of Mac, but has to be told which
    let arch: &[&str] = match target.as_str() {
        "aarch64-apple-darwin" => &["-arch", "arm64"],
        "x86_64-apple-darwin" => &["-arch", "x86_64"],
        _ => &[],
    };
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");

    let mut objects = Vec::with_capacity(sources.len());
    for (idx, rel) in sources.iter().enumerate() {
        let src_path = manifest_dir.join(rel);
        println!("cargo:rerun-if-changed={}", src_path.display());

        let obj_path = out_dir.join(format!("braids_{idx}.o"));
        let status = Command::new(&cxx)
            .args(arch)
            .arg("-c")
            .arg(&src_path)
            .arg("-o")
            .arg(&obj_path)
            .arg("-O3")
            .arg("-fwrapv")
            .arg("-fno-exceptions")
            .arg("-fno-rtti")
            .arg("-Wno-unused-parameter")
            // Rings' maths without its assembly, which is for the 32-bit ARM chip in the module
            .arg("-DTEST")
            .arg(format!("-I{}", vendor_dir.display()))
            .status()
            .unwrap_or_else(|e| panic!("failed to spawn {cxx}: {e}"));

        assert!(
            status.success(),
            "C++ compilation failed for {}",
            src_path.display()
        );
        objects.push(obj_path);
    }

    let lib_path = out_dir.join("libbraids_ffi.a");
    let mut ar_cmd = Command::new(&ar);
    ar_cmd.arg("rcs").arg(&lib_path);
    for obj in &objects {
        ar_cmd.arg(obj);
    }
    let status = ar_cmd
        .status()
        .unwrap_or_else(|e| panic!("failed to spawn {ar}: {e}"));
    assert!(status.success(), "archiving libbraids_ffi.a failed");

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=braids_ffi");
    println!("cargo:rustc-link-lib=m");
}
