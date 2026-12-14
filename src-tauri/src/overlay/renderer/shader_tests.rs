//! Parses and validates every WGSL source the renderer compiles.
//!
//! This runs without a GPU, so shader regressions fail `cargo test` instead of
//! only showing up when the overlay starts.

use naga::valid::{Capabilities, ValidationFlags, Validator};

fn check(name: &str, source: &str) {
    let module = match naga::front::wgsl::parse_str(source) {
        Ok(m) => m,
        Err(err) => panic!("{name}: {}", err.emit_to_string(source)),
    };
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::all());
    if let Err(err) = validator.validate(&module) {
        panic!("{name}: {err:?}");
    }
}

const COMMON: &str = include_str!("shaders/common.wgsl");
const PARTICLE_COMMON: &str = include_str!("shaders/particle_common.wgsl");

fn with_common(body: &str) -> String {
    format!("{COMMON}\n{body}")
}

fn with_particles(body: &str) -> String {
    format!("{COMMON}\n{PARTICLE_COMMON}\n{body}")
}

#[test]
fn render_shaders_compile() {
    check("sprite", &with_common(include_str!("shaders/sprite.wgsl")));
    check("pile", &with_common(include_str!("shaders/pile.wgsl")));
    check("frost", &with_common(include_str!("shaders/frost.wgsl")));
    check("occ", &with_common(include_str!("shaders/occ.wgsl")));
}

#[test]
fn compute_shaders_compile() {
    check(
        "particle-recycle",
        &with_particles(include_str!("shaders/particle_recycle.wgsl")),
    );
    check(
        "particle-emit",
        &with_particles(include_str!("shaders/particle_emit.wgsl")),
    );
    check(
        "particle-sim",
        &with_particles(include_str!("shaders/particle_sim.wgsl")),
    );
    check(
        "particle-compose",
        &with_particles(include_str!("shaders/particle_compose.wgsl")),
    );
}
