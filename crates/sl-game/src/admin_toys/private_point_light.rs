//! Fixed, non-interactive LightSourceToy prefab through the private visual path.

use super::*;
use sl_proto::values::encode;

/// A dynamic, shadowless point light for one explicitly selected viewer.
/// Range is the illumination radius in metres, not an observer radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointLightSpec {
    pub position: [f32; 3],
    pub color: [f32; 4],
    pub intensity: f32,
    pub range: f32,
}

impl PointLightSpec {
    /// Match the primitive world/color bounds and the light-spawner sliders.
    pub fn valid(self) -> bool {
        self.position
            .iter()
            .all(|v| v.is_finite() && v.abs() <= 100_000.0)
            && self.color.iter().all(|v| (0.0..=1.0).contains(v))
            && (0.0..=100.0).contains(&self.intensity)
            && (0.0..=100.0).contains(&self.range)
    }

    fn fields(self) -> [(&'static str, Value); 4] {
        [
            ("Position", vec3_json(self.position)),
            ("LightIntensity", json!(self.intensity)),
            ("LightRange", json!(self.range)),
            ("LightColor", color_json(self.color)),
        ]
    }
}

/// CEA's dynamic point light uses AdminToyBase.MovementSmoothing = 60.
const MOVEMENT_SMOOTHING: u8 = 60;
const ROTATION: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const SCALE: [f32; 3] = [1.0; 3];

impl AdminToys {
    pub(crate) fn spawn_private_point_light(
        &self,
        spec: PointLightSpec,
        recipient: ConnectionId,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<u32> {
        if !spec.valid() {
            return None;
        }
        let kind = ToyKind::LightSource;
        let template = self.templates.get(&kind)?;
        let schema = self.schema.as_deref()?;
        let point = schema.enum_value("LightType", "Point")?;
        let no_shadows = schema.enum_value("LightShadows", "None")?;
        let mut object = instantiate(&template.template);
        let fixed = [
            ("Rotation", quat_json(ROTATION)),
            ("Scale", vec3_json(SCALE)),
            ("MovementSmoothing", json!(MOVEMENT_SMOOTHING)),
            ("IsStatic", json!(false)),
            ("LightType", json!(point)),
            ("ShadowType", json!(no_shadows)),
        ];
        for (field, value) in spec.fields().into_iter().chain(fixed) {
            set_var(
                schema,
                &template.template,
                &mut object,
                kind.script(),
                field,
                value,
            )
            .ok()?;
        }
        // AdminToyBase's initial tail is its parent's net id: no parent.
        object
            .components
            .get_mut(template.component)?
            .state_mut()
            .initial_tail = vec![0; 4];
        object.position = spec.position;
        object.rotation = ROTATION;
        object.scale = SCALE;
        // Never register as a public admin toy, allocate a body, or fall back to broadcast.
        world.spawn_private_visual(server, object, recipient, now)
    }

    pub(crate) fn update_private_point_light(
        &self,
        net: u32,
        recipient: ConnectionId,
        spec: PointLightSpec,
        world: &mut World,
    ) -> Option<()> {
        if !spec.valid() || world.private_visual_recipient(net) != Some(recipient) {
            return None;
        }
        let template = self.templates.get(&ToyKind::LightSource)?;
        let behaviour = template.template.behaviours.get(template.component)?;
        let schema = self.schema.as_deref()?;
        let object = world.get_mut(net)?;
        if object.asset_id != template.template.asset_id {
            return None;
        }
        let sync = &mut object
            .components
            .get_mut(template.component)?
            .state_mut()
            .sync_vars;
        // Encode all fields before changing any live state or dirty bits.
        let mut changes = Vec::with_capacity(4);
        for (field, value) in spec.fields() {
            let index = behaviour.sync_var_index(field)?;
            if index >= sync.len() {
                return None;
            }
            let mut writer = NetworkWriter::new();
            encode(
                schema,
                &mut writer,
                &behaviour.sync_vars[index].1,
                Some(&value),
            )
            .ok()?;
            changes.push((index, writer.into_bytes()));
        }
        for (index, bytes) in changes {
            sync.set(index, bytes);
        }
        object.position = spec.position;
        Some(())
    }

    pub(crate) fn destroy_private_point_light(
        &self,
        net: u32,
        recipient: ConnectionId,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(template) = self.templates.get(&ToyKind::LightSource) else {
            return false;
        };
        if !world
            .get(net)
            .is_some_and(|object| object.asset_id == template.template.asset_id)
        {
            return false;
        }
        world.destroy_private_visual(server, net, recipient, now)
    }
}
