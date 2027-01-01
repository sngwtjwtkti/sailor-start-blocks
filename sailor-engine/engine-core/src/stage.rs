//! One way to set the stage for a game. Desktop, headless captures and the browser all call this before they build the renderer, so a game's models,
//! actor, ground, air, light and plants are the same everywhere. (The browser used to skip every one of these.)
use crate::{environment, game::Project, perspective, renderer, scenedir, terrain::{self, Plant}};

/// Applies everything `p` says about how its world looks and returns the plants to draw.
pub fn set(p: &Project, class: scenedir::DeviceClass) -> Vec<Plant> {
    let cam = &p.player.camera;
    renderer::set_blur(cam.dof.unwrap_or(0.0), cam.motion_blur.unwrap_or(0.0));
    renderer::set_models(crate::actor::game_meshes(p));
    if let Some(e) = &p.environment {
        renderer::set_air(e.air); renderer::set_ground(e.ground.as_ref()); renderer::set_wild(e.plants);
        renderer::set_forest_floor(e.biome.floor()); environment::apply_time_of_day(e);
    }
    scenedir::for_project(p, class).unwrap_or_else(terrain::scatter)
}
/// Points the follow camera the way the game asks, with the obstacles it must see around.
pub fn frame(p: &Project, follow: &mut crate::camera::FollowCamera) { follow.configure(&perspective::resolve(&p.player.camera), perspective::occluders(p)); }
