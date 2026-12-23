#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PreviewError {
    #[error("This file is damaged, or it holds something other than its name says.")]
    Damaged,
    #[error("This picture is too large to show.")]
    TooLarge,
    #[error("This kind of file can't be shown here.")]
    Unsupported,
    #[error("This PDF needs a password.")]
    Locked,
    #[error("This PDF has no pages.")]
    Empty,
}
