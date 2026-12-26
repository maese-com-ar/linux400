//! A menu is always reloaded on a numbered selection. No data from a
//! previous job, revoked object or changed definition can launch an option.
use super::{ScreenId, ScreenResult, SessionContext};
use l400::{
    cmd::builtin_menu,
    menu::{Definition, Item, qualified},
};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Menu {
    pub name: String,
    pub id: String,
    pub title: String,
    pub items: Vec<(String, String, String)>,
}

fn target(value: &str) -> bool {
    value == "*INL"
        || builtin_menu(value)
        || qualified(value).is_ok()
        || (value.len() <= 10 && l400::object::validate_object_name(value).is_ok())
}
fn identity(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|x| x.is_ascii_hexdigit())
}

pub(crate) fn menu_route(args: &[String], runtime: bool) -> Option<ScreenResult> {
    let (mut name, mut id) = (None, None);
    for (n, token) in args.iter().enumerate() {
        match l400::cl::named_argument(token).ok()? {
            Some((key, value)) if key == "MENU" && name.is_none() => {
                name = Some(l400::cl::decode_value(&value))
            }
            Some((key, value)) if key == "OBJID" && id.is_none() => {
                id = Some(l400::cl::decode_value(&value))
            }
            None if n == 0 => name = Some(l400::cl::decode_value(token)),
            _ => return None,
        }
    }
    let name = name?.trim().to_ascii_uppercase();
    if !target(&name) {
        return None;
    }
    if builtin_menu(&name) {
        if id.is_some() {
            return None;
        }
        return Some(if name == "MAIN" {
            ScreenResult::goto(ScreenId::MainMenu)
        } else {
            ScreenResult::with_data(ScreenId::CommandMenu, name)
        });
    }
    if !runtime {
        return None;
    }
    let data = match id {
        Some(id) if identity(&id) => format!("{name} {id}"),
        Some(_) => return None,
        None => name,
    };
    Some(ScreenResult::with_data(ScreenId::CommandMenu, data))
}

impl Menu {
    pub fn load(session: &SessionContext, name: &str, id: Option<&str>) -> Option<Self> {
        if !session.uses_runtime() || !target(name) {
            return None;
        }
        let mut args = vec![format!("MENU({name})")];
        if let Some(id) = id {
            if !identity(id) {
                return None;
            }
            args.push(format!("OBJID({id})"));
        }
        let result = session.execute_runtime("GO", &args).ok()?;
        let [table] = result.tables.as_slice() else {
            return None;
        };
        if table.columns != ["MENU", "OBJID", "TITLE", "OPTION", "LABEL", "COMMAND"]
            || table.rows.len() > 11
        {
            return None;
        }
        let [Some(resolved), Some(current), Some(title), ..] = table.rows.first()?.as_slice()
        else {
            return None;
        };
        if id.is_some_and(|expected| expected != current)
            || (name != "*INL" && name != resolved && resolved.rsplit('/').next() != Some(name))
        {
            return None;
        }
        let mut menu = Self {
            name: resolved.clone(),
            id: current.clone(),
            title: title.clone(),
            items: Vec::new(),
        };
        if current.is_empty() {
            return (builtin_menu(resolved)
                && table.rows.len() == 1
                && title.is_empty()
                && table.rows[0][3..] == [None, None, None])
            .then_some(menu);
        }
        qualified(resolved).ok()?;
        if !identity(current) {
            return None;
        }
        let mut definition = Definition {
            version: 1,
            title: title.clone(),
            options: vec![],
        };
        for row in &table.rows {
            let [
                Some(key),
                Some(active),
                Some(text),
                Some(number),
                Some(label),
                Some(command),
            ] = row.as_slice()
            else {
                return None;
            };
            if key != resolved || active != current || text != title {
                return None;
            }
            let item = Item {
                number: number.parse().ok()?,
                label: label.clone(),
                command: command.clone(),
            };
            if item.number.to_string() != *number {
                return None;
            }
            definition.options.push(item);
            menu.items
                .push((number.clone(), label.clone(), command.clone()));
        }
        definition.validate().ok()?;
        Some(menu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn route(input: &str, runtime: bool) -> Option<ScreenResult> {
        menu_route(&l400::cl::tokenize(input).unwrap(), runtime)
    }
    #[test]
    fn menu_targets_are_strict_and_preserve_identity() {
        assert_eq!(
            route("MENU(*INL)", true).unwrap().data.as_deref(),
            Some("*INL")
        );
        assert!(route("QGPL/TOOLS", false).is_none());
        assert_eq!(
            route("qgpl/tools", true).unwrap().data.as_deref(),
            Some("QGPL/TOOLS")
        );
        let id = "1234567890abcdef1234567890abcdef";
        assert_eq!(
            route(&format!("MENU(QGPL/T) OBJID({id})"), true)
                .unwrap()
                .data
                .unwrap(),
            format!("QGPL/T {id}")
        );
        for bad in [
            "../INVALID",
            "MENU(QGPL/T) OTHER(X)",
            "MAIN EXTRA",
            "MENU(MAIN) MENU(USER)",
            "MENU(T) OBJID()",
            "MENU(QTEMP/ABC)",
            "MENU(T) OBJID(X)",
        ] {
            assert!(route(bad, true).is_none(), "{bad}");
        }
    }
}
