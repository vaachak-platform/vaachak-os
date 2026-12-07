#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(target_os = "none")]
extern crate alloc;

#[cfg(target_os = "none")]
mod vaachak_x4;

#[cfg(not(target_os = "none"))]
fn main() {
    println!("Vaachak X4 host placeholder: vaachak=x4-runtime-ready");
}
