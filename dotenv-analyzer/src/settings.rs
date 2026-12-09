#[derive(Debug, Default, Clone, Copy)]
pub struct Settings<'a> {
    pub incorrect_delimiter_extra_chars: &'a [char],
}
