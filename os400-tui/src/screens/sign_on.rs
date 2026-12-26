use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;

use crate::{
    auth::authenticate_linux_user,
    screens::{Screen, ScreenId, ScreenResult},
    style::*,
    widgets::input_field::InputField,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActiveField {
    User,
    Password,
    Program,
    InitialMenu,
    CurrentLibrary,
}

type AuthValidator = fn(&str, &str) -> Result<(), String>;

pub struct SignOnScreen {
    fields: Vec<InputField>,
    active_field: ActiveField,
    message: Option<String>,
    validator: AuthValidator,
}

impl SignOnScreen {
    pub fn new() -> Self {
        Self {
            fields: vec![
                InputField::new("User  . . . . . . . . . . . .", 10)
                    .uppercase()
                    .required(),
                InputField::new("Password  . . . . . . . . . .", 128)
                    .masked()
                    .required(),
                InputField::new("Program/procedure . . . . . .", 21)
                    .with_value("*NONE")
                    .uppercase(),
                InputField::new("Menu  . . . . . . . . . . . .", 21)
                    .with_value("*INL")
                    .uppercase(),
                InputField::new("Current library . . . . . . .", 10)
                    .with_value("QGPL")
                    .uppercase(),
            ],
            active_field: ActiveField::User,
            message: None,
            validator: authenticate_linux_user,
        }
    }

    #[cfg(test)]
    fn with_validator(validator: AuthValidator) -> Self {
        let mut screen = Self::new();
        screen.validator = validator;
        screen.fields[0] = screen.fields[0]
            .clone()
            .with_value(crate::auth::DEFAULT_SIGNON_USER);
        screen.fields[1] = screen.fields[1]
            .clone()
            .with_value(crate::auth::DEFAULT_SIGNON_PASSWORD);
        screen
    }

    pub fn with_message(message: String) -> Self {
        let mut screen = Self::new();
        screen.message = Some(message);
        screen
    }

    fn attempt_sign_on(&mut self) -> ScreenResult {
        let user = self.fields[0].value.trim().to_uppercase();
        let password = &self.fields[1].value;

        if user.is_empty() {
            self.message = Some("Enter a user profile.".to_string());
            self.active_field = ActiveField::User;
            return ScreenResult::none();
        }

        if user.eq_ignore_ascii_case("ROOT") {
            self.message = Some("Profile ROOT is not available on Waimanu Linux.".to_string());
            self.fields[1].clear();
            self.active_field = ActiveField::User;
            return ScreenResult::none();
        }

        if password.is_empty() {
            self.message = Some("Enter a password.".to_string());
            self.active_field = ActiveField::Password;
            return ScreenResult::none();
        }

        let menu = self.fields[3].value.trim().to_uppercase();
        if menu != "*INL"
            && !crate::screens::main_menu::MainMenu::valid_menu(&menu)
            && l400::menu::qualified(&menu).is_err()
        {
            self.message = Some("CPF6A00 Initial menu not available.".into());
            self.active_field = ActiveField::InitialMenu;
            return ScreenResult::none();
        }
        let library = self.fields[4].value.trim().to_uppercase();
        if library.is_empty()
            || !library
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_#$@".contains(c))
        {
            self.message = Some("CPF0006 Current library not valid.".into());
            self.active_field = ActiveField::CurrentLibrary;
            return ScreenResult::none();
        }
        match (self.validator)(&user, password) {
            Ok(()) => {
                self.message = None;
                ScreenResult::with_data(
                    ScreenId::MainMenu,
                    serde_json::json!({
                        "user": user, "library": library, "menu": menu,
                        "program": self.fields[2].value.trim().to_uppercase()
                    })
                    .to_string(),
                )
            }
            Err(error) => {
                self.message = Some(error);
                self.fields[1].clear();
                self.active_field = ActiveField::Password;
                ScreenResult::none()
            }
        }
    }

    fn field_index(&self) -> usize {
        match self.active_field {
            ActiveField::User => 0,
            ActiveField::Password => 1,
            ActiveField::Program => 2,
            ActiveField::InitialMenu => 3,
            ActiveField::CurrentLibrary => 4,
        }
    }
    fn move_focus(&mut self, backwards: bool) {
        let index = (self.field_index() + if backwards { 4 } else { 1 }) % 5;
        self.active_field = [
            ActiveField::User,
            ActiveField::Password,
            ActiveField::Program,
            ActiveField::InitialMenu,
            ActiveField::CurrentLibrary,
        ][index];
    }
    fn active_field_mut(&mut self) -> &mut InputField {
        let index = self.field_index();
        &mut self.fields[index]
    }
}

impl Screen for SignOnScreen {
    fn contextual_help(&self) -> Vec<String> {
        [
            "Use your assigned user profile and password to sign on.",
            "Tab or Down moves to the next field. Shift+Tab or Up goes back.",
            "Use *INL for the profile menu, MAIN or a library/menu name.",
            "Leave *NONE to start at the selected menu without calling a program.",
            "Enter signs on. F3 exits from the sign-on display.",
            "Use the function keys listed on the current display.",
            "Shift+F1 through Shift+F12 sends F13 through F24.",
        ]
        .map(str::to_owned)
        .into()
    }

    fn render(&mut self, frame: &mut Frame) {
        use crate::screens::classic;
        let area = crate::screens::screen_area(frame);
        classic::title(frame, area, "", "Waimanu Linux Sign On");
        let right = area.width.saturating_sub(25);
        classic::line(frame, area, 3, right, "Subsystem: QINTER", STYLE_NORMAL);
        classic::line(frame, area, 4, right, "Display:   DSP01", STYLE_NORMAL);
        let active = self.field_index();
        for (index, field) in self.fields.iter_mut().enumerate() {
            field.active = index == active;
            field.render(frame, classic::field_area(area, 6 + index as u16, 1));
        }
        if let Some(message) = &self.message {
            classic::line(
                frame,
                area,
                area.height.saturating_sub(4),
                1,
                message,
                STYLE_ERROR,
            );
        }
        classic::line(
            frame,
            area,
            area.height.saturating_sub(2),
            1,
            "F3=Exit   Enter=Sign on",
            STYLE_HELP,
        );
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        match key.code {
            KeyCode::F(3) | KeyCode::Esc => ScreenResult::exit(),
            KeyCode::Tab | KeyCode::Down => {
                self.move_focus(false);
                ScreenResult::none()
            }
            KeyCode::BackTab | KeyCode::Up => {
                self.move_focus(true);
                ScreenResult::none()
            }
            KeyCode::Enter => self.attempt_sign_on(),
            KeyCode::Backspace => {
                self.active_field_mut().delete_back();
                self.message = None;
                ScreenResult::none()
            }
            KeyCode::Delete => {
                self.active_field_mut().delete_forward();
                self.message = None;
                ScreenResult::none()
            }
            KeyCode::Left => {
                self.active_field_mut().move_left();
                ScreenResult::none()
            }
            KeyCode::Right => {
                self.active_field_mut().move_right();
                ScreenResult::none()
            }
            KeyCode::Home => {
                self.active_field_mut().move_home();
                ScreenResult::none()
            }
            KeyCode::End => {
                self.active_field_mut().move_end();
                ScreenResult::none()
            }
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                self.active_field_mut().insert_char(c);
                self.message = None;
                ScreenResult::none()
            }
            _ => ScreenResult::none(),
        }
    }
}

impl Default for SignOnScreen {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::from(code)
    }

    fn ok_validator(_: &str, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn err_validator(_: &str, _: &str) -> Result<(), String> {
        Err("User or password not correct.".to_string())
    }

    #[test]
    fn enter_with_valid_credentials_goes_to_main_menu() {
        let mut screen = SignOnScreen::with_validator(ok_validator);
        let result = screen.handle_key(key(KeyCode::Enter));

        assert_eq!(result.next, Some(ScreenId::MainMenu));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&result.data.unwrap()).unwrap()["user"],
            "QSECOFR"
        );
    }

    #[test]
    fn credentials_start_blank_and_backtab_moves_backwards() {
        let mut screen = SignOnScreen::new();
        assert!(screen.fields[0].value.is_empty() && screen.fields[1].value.is_empty());
        screen.handle_key(key(KeyCode::BackTab));
        assert_eq!(screen.active_field, ActiveField::CurrentLibrary);
        screen.handle_key(key(KeyCode::Tab));
        assert_eq!(screen.active_field, ActiveField::User);
    }

    #[test]
    fn root_profile_is_rejected() {
        let mut screen = SignOnScreen::with_validator(ok_validator);
        screen.fields[0].value = "ROOT".to_string();
        screen.fields[0].cursor = screen.fields[0].value.len();
        let result = screen.handle_key(key(KeyCode::Enter));

        assert_eq!(result.next, None);
        assert_eq!(
            screen.message.as_deref(),
            Some("Profile ROOT is not available on Waimanu Linux.")
        );
    }

    #[test]
    fn invalid_credentials_clear_password() {
        let mut screen = SignOnScreen::with_validator(err_validator);
        screen.fields[1].value = "badpass".to_string();
        screen.fields[1].cursor = screen.fields[1].value.len();

        let result = screen.handle_key(key(KeyCode::Enter));

        assert_eq!(result.next, None);
        assert!(screen.fields[1].value.is_empty());
    }

    #[test]
    fn backspace_deletes_char_in_active_field() {
        let mut screen = SignOnScreen::new();
        screen.fields[0].value = "QSECOFR".to_string();
        screen.fields[0].cursor = screen.fields[0].value.len();
        screen.active_field = ActiveField::User;

        screen.handle_key(key(KeyCode::Backspace));
        assert_eq!(screen.fields[0].value, "QSECOF");
    }

    #[test]
    fn delete_forward_removes_char() {
        let mut screen = SignOnScreen::new();
        screen.fields[0].value = "QSECOFR".to_string();
        screen.fields[0].cursor = 3;
        screen.active_field = ActiveField::User;

        screen.handle_key(key(KeyCode::Delete));
        assert_eq!(screen.fields[0].value, "QSEOFR");
    }

    #[test]
    fn arrow_keys_move_cursor() {
        let mut screen = SignOnScreen::new();
        screen.fields[0].value = "QSECOFR".to_string();
        screen.fields[0].cursor = 4;
        screen.active_field = ActiveField::User;

        screen.handle_key(key(KeyCode::Left));
        assert_eq!(screen.fields[0].cursor, 3);

        screen.handle_key(key(KeyCode::Right));
        assert_eq!(screen.fields[0].cursor, 4);
    }

    #[test]
    fn home_end_keys_work() {
        let mut screen = SignOnScreen::new();
        screen.fields[0].value = "QSECOFR".to_string();
        screen.fields[0].cursor = 4;
        screen.active_field = ActiveField::User;

        screen.handle_key(key(KeyCode::Home));
        assert_eq!(screen.fields[0].cursor, 0);

        screen.handle_key(key(KeyCode::End));
        assert_eq!(screen.fields[0].cursor, 7);
    }
}
