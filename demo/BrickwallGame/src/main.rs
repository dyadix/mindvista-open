use macroquad::prelude::*;

use brickwall_game::game::{
    FixedTimestep, GameState, InputLatch, InputState, VIRTUAL_HEIGHT, VIRTUAL_WIDTH,
    VirtualViewport,
};
use brickwall_game::physics::Vec2 as SimVec2;
use brickwall_game::render;

fn window_conf() -> Conf {
    Conf {
        window_title: "Brickwall Game".to_owned(),
        window_width: VIRTUAL_WIDTH as i32,
        window_height: VIRTUAL_HEIGHT as i32,
        window_resizable: true,
        high_dpi: true,
        ..Default::default()
    }
}

fn read_desktop_input(viewport: &VirtualViewport) -> InputState {
    let (mouse_x, mouse_y) = mouse_position();
    let pointer_x = if mouse_delta_position().length_squared() > 0.0 {
        viewport
            .screen_to_virtual_clamped(SimVec2::new(mouse_x, mouse_y))
            .map(|pos| pos.x)
    } else {
        None
    };

    InputState {
        move_left: is_key_down(KeyCode::Left) || is_key_down(KeyCode::A),
        move_right: is_key_down(KeyCode::Right) || is_key_down(KeyCode::D),
        pointer_x,
        launch_or_fire: is_key_pressed(KeyCode::Space)
            || is_mouse_button_pressed(MouseButton::Left),
        pause_pressed: is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P),
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut state = GameState::new();
    let mut timestep = FixedTimestep::default();
    let mut input_latch = InputLatch::default();

    loop {
        let viewport = VirtualViewport::fit(screen_width(), screen_height());
        let raw_input = read_desktop_input(&viewport);
        input_latch.push_frame_input(raw_input);

        let frame_dt = get_frame_time();
        timestep.advance(frame_dt, |fixed_dt| {
            let step_input = input_latch.take_step_input();
            state.update(fixed_dt, &step_input);
        });

        render::render_frame(&state, &viewport);
        next_frame().await;
    }
}
