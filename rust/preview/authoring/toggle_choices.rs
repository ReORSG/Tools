use std::collections::BTreeMap;

/// The caller supplies registry order, including the original order of browser object keys.
pub(super) fn initial_choices<'a>(
    members: impl Iterator<Item = (&'a str, &'a str)>,
) -> BTreeMap<String, String> {
    let mut choices = BTreeMap::new();
    for (name, group) in members {
        if !group.is_empty() && !choices.contains_key(group) {
            choices.insert(group.to_owned(), name.to_owned());
        }
    }
    choices
}
