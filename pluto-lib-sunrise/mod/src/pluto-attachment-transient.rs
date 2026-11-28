//Read an already-materialized, strictly transient attachment through a shared
//world borrow. No lazy decoding, insertion, persistence or sync is permitted.
//The owning game phase initializes the value through the normal mutable API.
use sunrise_mod_runtime::attachments::{AttachmentError, AttachmentType, Attachments};

pub fn peek<'a, T: Clone + Send + Sync + 'static>(
    attachments: &'a Attachments,
    ty: &AttachmentType<T>,
) -> Result<Option<&'a T>, AttachmentError> {
    // A shared read must never materialize saved data or bypass a holder's
    // copy/sync policy. This bridge is only for native transient services.
    if ty.codec.is_some() || ty.copy_on_death || ty.sync_codec.is_some() {
        return Err(AttachmentError::InvalidCopyPolicy);
    }
    match attachments.entry(ty.namespace, ty.name)? {
        Some(entry) => entry.read(ty).map(Some),
        None => Ok(None),
    }
}
