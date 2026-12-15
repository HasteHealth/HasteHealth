//! An `Attachment` of any release, held as a value of the open type: what an
//! operation every release defines alike reads of one and builds.

use crate::r4::generated::types as r4_types;
use crate::shared::generated::{
    FHIRRelease,
    types::{ExtensionValueTypeChoice, FHIRBase64Binary, FHIRCode},
};

/// What is read of an `Attachment`, of any release.
pub trait AttachmentView {
    fn content_type(&self) -> Option<&str>;
    /// The content, base64 encoded.
    fn data(&self) -> Option<&str>;
}

impl AttachmentView for r4_types::Attachment {
    fn content_type(&self) -> Option<&str> {
        self.contentType
            .as_ref()
            .and_then(|content_type| content_type.value.as_deref())
    }

    fn data(&self) -> Option<&str> {
        self.data.as_ref().and_then(|data| data.value.as_deref())
    }
}

impl ExtensionValueTypeChoice {
    /// The `Attachment` this value is, of whichever release, or `None` if it
    /// is another type.
    #[must_use]
    pub fn as_attachment(&self) -> Option<&dyn AttachmentView> {
        match self {
            ExtensionValueTypeChoice::R4(r4_types::ExtensionValue::Attachment(attachment)) => {
                Some(attachment.as_ref())
            }
            _ => None,
        }
    }
}

impl FHIRRelease {
    /// This release's `Attachment` of `data`, base64 encoded, as a value of
    /// the open type. `None` if the release has no model.
    #[must_use]
    pub fn attachment(
        self,
        content_type: String,
        data: Option<String>,
    ) -> Option<ExtensionValueTypeChoice> {
        match self {
            FHIRRelease::R4 => Some(ExtensionValueTypeChoice::R4(
                r4_types::ExtensionValue::Attachment(Box::new(r4_types::Attachment {
                    contentType: Some(Box::new(FHIRCode {
                        value: Some(content_type),
                        ..Default::default()
                    })),
                    data: Some(Box::new(FHIRBase64Binary {
                        value: data,
                        ..Default::default()
                    })),
                    ..Default::default()
                })),
            )),
            FHIRRelease::R5 => None,
        }
    }
}
