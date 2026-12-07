//! Threads where the platform has them, inline where it does not (browsers: wasm32 has no std::thread).
//! `par::scope` mirrors `std::thread::scope`; on wasm every `spawn` runs its closure immediately.
#[cfg(not(target_arch = "wasm32"))]
pub use std::thread::scope;
#[cfg(not(target_arch = "wasm32"))]
pub fn parallelism() -> usize { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) }

#[cfg(target_arch = "wasm32")]
pub fn parallelism() -> usize { 1 }
#[cfg(target_arch = "wasm32")]
pub struct Scope<'scope, 'env: 'scope> { _p: std::marker::PhantomData<(&'scope mut &'scope (), &'env mut &'env ())> }
#[cfg(target_arch = "wasm32")]
pub struct Handle<T>(T);
#[cfg(target_arch = "wasm32")]
impl<T> Handle<T> { pub fn join(self) -> Result<T, Box<dyn std::any::Any + Send + 'static>> { Ok(self.0) } }
#[cfg(target_arch = "wasm32")]
impl<'scope, 'env> Scope<'scope, 'env> {
    pub fn spawn<F, T>(&'scope self, f: F) -> Handle<T> where F: FnOnce() -> T + Send + 'scope, T: Send + 'scope { Handle(f()) }
}
#[cfg(target_arch = "wasm32")]
pub fn scope<'env, F, T>(f: F) -> T where F: for<'scope> FnOnce(&'scope Scope<'scope, 'env>) -> T { f(&Scope { _p: std::marker::PhantomData }) }

#[cfg(test)]
mod prof {
    use std::time::Instant;
    #[test]
    #[ignore]
    fn startup_costs() {
        let t = |n: &str, t0: Instant| eprintln!("PROF {n}: {:.2}s", t0.elapsed().as_secs_f32());
        let a = Instant::now(); let _ = crate::material::generate(); t("material::generate", a);
        let a = Instant::now(); let p = crate::character::CharacterParams::selected(); let (c, k) = crate::character::generate_controlled(&p, crate::character::Expression::selected(), &crate::facial_channels::Controls::default()); t("character", a);
        let a = Instant::now(); let _ = crate::character_face_rig::MeshRig::bake(&c, &p); let _ = crate::character_face_rig::MeshRig::bake(&k, &p); t("face rig bake", a);
        let a = Instant::now(); let _ = crate::character_shading::diffusion_map(crate::material::SIZE); t("diffusion_map", a);
        let a = Instant::now(); let _ = crate::terrain::canopy_mesh(); let _ = crate::terrain::rock_mesh(); let _ = crate::terrain::trunk_mesh(); t("terrain meshes", a);
        let a = Instant::now(); let _ = crate::mesh_gen::creature(1); let _ = crate::mesh_gen::creature(crate::mesh_gen::mythic_seed()); t("2 creatures", a);
        let a = Instant::now(); let _ = crate::mesh_gen::vehicle_body(); let _ = crate::mesh_gen::wheel(); let _ = crate::mesh_gen::arch(); let _ = crate::mesh_gen::vehicle_glass(); let _ = crate::mesh_gen::vehicle_interior(); t("vehicle+arch", a);
    }
}
