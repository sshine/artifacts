//! The front page: an animation, and not one word of explanation.
//!
//! Cut from the zensical-spiral project; front/README.md says exactly what
//! was cut and why. Embedded with `include_str!` — crate2nix sandboxes each
//! crate to its own directory, so an asset above the crate would be outside
//! the build, and the page is one push with the server either way.

pub const INDEX: &str = include_str!("../front/index.html");

const STYLE: &str = include_str!("../front/style.css");
const FRONT: &str = include_str!("../front/src/front.js");
const STAGE: &str = include_str!("../front/src/stage.js");
const SWARM: &str = include_str!("../front/src/swarm.js");
const CAMERA: &str = include_str!("../front/src/camera.js");
const INTEGRATE: &str = include_str!("../front/src/integrate.js");
const SYSTEMS: &str = include_str!("../front/src/systems.js");

/// One of the page's own files, by the path the HTML refers to it as.
///
/// A hand-written match rather than a walk of the directory: `include_str!`
/// names each file, and a path the page cannot ask for has no reason to
/// answer.
pub fn asset(path: &str) -> Option<(&'static str, &'static str)> {
    match path {
        "style.css" => Some((STYLE, "text/css")),
        "src/front.js" => Some((FRONT, "text/javascript")),
        "src/stage.js" => Some((STAGE, "text/javascript")),
        "src/swarm.js" => Some((SWARM, "text/javascript")),
        "src/camera.js" => Some((CAMERA, "text/javascript")),
        "src/integrate.js" => Some((INTEGRATE, "text/javascript")),
        "src/systems.js" => Some((SYSTEMS, "text/javascript")),
        _ => None,
    }
}
