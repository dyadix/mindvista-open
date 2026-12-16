use macroquad::prelude::*;

use brickwall_game::game::{GameState, InputState, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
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

fn read_desktop_input() -> InputState {
    let (mouse_x, _) = mouse_position();
    let pointer_x = if mouse_delta_position().length_squared() > 0.0 {
        Some(mouse_x)
    } else {
        None
    };

    InputState {
        move_left: is_key_down(KeyCode::Left) || is_key_down(KeyCode::A),
        move_right: is_key_down(KeyCode::Right) || is_key_down(KeyCode::D),
        pointer_x,
        launch_or_fire: is_key_pressed(KeyCode::Space) || is_mouse_button_pressed(MouseButton::Left),
        pause_pressed: is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P),
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut state = GameState::new();

    loop {
        let dt = get_frame_time();
        let input = read_desktop_input();
        state.update(dt, &input);
        render::render_frame(&state);
        next_frame().await;
    }
}
