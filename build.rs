fn main() {
    slint_build::compile("ui/main.slint")
        .expect("Slint-Oberflaeche konnte nicht kompiliert werden");
}
