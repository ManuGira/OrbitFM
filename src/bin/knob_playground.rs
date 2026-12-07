fn main() {
    truce_standalone::run_with::<orbit_fm::PlaygroundPlugin>(truce_standalone::Defaults {
        input_enabled: Some(false),
        output_enabled: Some(false),
    });
}
