/// ECMAScript WhiteSpace and LineTerminator include BOM and exclude NEXT LINE.
pub(crate) fn is_whitespace(character: char) -> bool {
    character == '\u{feff}' || (character.is_whitespace() && character != '\u{85}')
}
