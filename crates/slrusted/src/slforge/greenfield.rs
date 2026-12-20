mod events;
mod provider;
mod reads;
mod wire;

#[cfg(test)]
mod tests {
    use super::{provider, wire};

    #[test]
    fn rejected_read_context_never_publishes_a_result() {
        let services = provider::services();
        let read = services.try_get_effective_view_position.unwrap();
        let player = wire::EntityHandle { id: 17, generation: 4 };
        let mut value = wire::Vec3f { x: 31.0, y: 32.0, z: 33.0 };
        // SAFETY: a null opaque token must be rejected; the output is valid, writable storage.
        let status = unsafe { read(core::ptr::null_mut(), player, &mut value) };
        assert_eq!(status, wire::ReadStatus::ContextRejected as i32);
        assert_eq!([value.x, value.y, value.z], [31.0, 32.0, 33.0]);
    }
}
