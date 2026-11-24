//! Sailor Engine — opens a window and runs the frame loop.
mod camera;
mod renderer;
mod sim;

use std::{sync::Arc, time::Instant};
use winit::{application::ApplicationHandler, event::WindowEvent, event_loop::{ActiveEventLoop, EventLoop}, window::{Window, WindowId}};

struct App { window: Option<Arc<Window>>, renderer: Option<renderer::Renderer>, clock: sim::Clock, world: sim::World, last: Instant }

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() { return; }
        let w = Arc::new(el.create_window(Window::default_attributes().with_title("Sailor Engine")).expect("window"));
        self.renderer = Some(renderer::Renderer::new(w.clone()));
        w.request_redraw();
        self.window = Some(w);
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => if let Some(r) = &mut self.renderer { r.resize(s.width, s.height) },
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                for _ in 0..self.clock.advance((now - self.last).as_secs_f64()) { self.world.step(); }
                self.last = now;
                if let Some(r) = &mut self.renderer { r.render(self.world.model()); }
                if let Some(w) = &self.window { w.request_redraw(); }
            }
            _ => {}
        }
    }
}

fn main() {
    let el = EventLoop::new().expect("event loop");
    let mut app = App { window: None, renderer: None, clock: sim::Clock::new(), world: sim::World::new(), last: Instant::now() };
    el.run_app(&mut app).expect("run");
}
