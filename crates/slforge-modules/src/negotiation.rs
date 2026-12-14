//! Owner-side service schema negotiation. No change to the ABI-22 bridge.
use crate::{Contract, ServiceError, ServiceEvent};
use sha2::{Digest, Sha256};
use std::fmt;
use std::sync::Weak;

/// SHA-256 of the canonical v1 service wire schema, independent of host ABI tables.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ContractFingerprint(pub [u8; 32]);

impl fmt::Display for ContractFingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

#[derive(Debug)]
pub(super) struct ServiceGeneration;

/// Process-local capability issued by one GameApp for one provider registration.
/// A copied binding never keeps the provider or generation live.
#[derive(Clone, Debug)]
pub struct ServiceBinding {
    pub(super) service: String,
    pub(super) generation: Weak<ServiceGeneration>,
}

/// Event captured from a native provider. Validate for a binding with GameApp::event_for
/// before delivering after an owner-side queue. It intentionally is not a wire envelope.
#[derive(Clone, Debug)]
pub struct StampedServiceEvent {
    pub(super) event: ServiceEvent,
    pub(super) generation: Weak<ServiceGeneration>,
}

fn invalid(message: impl Into<String>) -> ServiceError {
    ServiceError {
        code: "invalid_schema".into(),
        message: message.into(),
    }
}

fn put_length(out: &mut Sha256, n: usize) -> Result<(), ServiceError> {
    let n = u32::try_from(n).map_err(|_| invalid("schema member count or length exceeds u32"))?;
    out.update(n.to_le_bytes());
    Ok(())
}

fn put_name(out: &mut Sha256, s: &str) -> Result<(), ServiceError> {
    if s.is_empty() {
        return Err(invalid("empty name or type in wire schema"));
    }
    put_length(out, s.len())?;
    out.update(s.as_bytes());
    Ok(())
}

fn sorted_unique<T>(items: &[T], name: impl Fn(&T) -> &str) -> Result<Vec<&T>, ServiceError> {
    let mut sorted = items.iter().collect::<Vec<_>>();
    sorted.sort_unstable_by(|a, b| name(a).cmp(name(b)));
    if sorted.windows(2).any(|p| name(p[0]) == name(p[1])) {
        return Err(invalid("duplicate wire name"));
    }
    Ok(sorted)
}

fn put_parameters(out: &mut Sha256, parameters: &[crate::Parameter]) -> Result<(), ServiceError> {
    sorted_unique(parameters, |item| &item.name)?;
    put_length(out, parameters.len())?;
    // The positional wire order is declared, not alphabetical.
    for parameter in parameters {
        put_name(out, &parameter.name)?;
        put_name(out, &parameter.cs_type)?;
    }
    Ok(())
}

impl Contract {
    /// Digest only explicit wire contract information. C# class, namespace,
    /// display names and discovery/registration order are not wire properties.
    /// Within a DTO or method argument list, order is semantic even for equal widths.
    pub fn fingerprint(&self) -> Result<ContractFingerprint, ServiceError> {
        let mut out = Sha256::new();
        out.update(b"SLForge native service schema\0v1\0");
        put_name(&mut out, &self.service_id)?;
        if self.version == 0 {
            return Err(invalid("service version zero"));
        }
        out.update(self.version.to_le_bytes());

        let dtos = sorted_unique(&self.dtos, |item| &item.name)?;
        put_length(&mut out, dtos.len())?;
        for dto in dtos {
            if self.enums.iter().any(|e| e.name == dto.name) {
                return Err(invalid("DTO and enum share a wire name"));
            }
            put_name(&mut out, &dto.name)?;
            put_parameters(&mut out, &dto.fields)?;
        }

        let enums = sorted_unique(&self.enums, |item| &item.name)?;
        put_length(&mut out, enums.len())?;
        for item in enums {
            put_name(&mut out, &item.name)?;
            let values = sorted_unique(&item.values, |value| &value.name)?;
            put_length(&mut out, values.len())?;
            for value in values {
                put_name(&mut out, &value.name)?;
                out.update(value.value.to_le_bytes());
            }
        }

        let methods = sorted_unique(&self.methods, |item| &item.name)?;
        put_length(&mut out, methods.len())?;
        for method in methods {
            put_name(&mut out, &method.name)?;
            put_parameters(&mut out, &method.parameters)?;
            put_name(&mut out, &method.result)?;
        }

        let events = sorted_unique(&self.events, |item| &item.name)?;
        put_length(&mut out, events.len())?;
        for event in events {
            put_name(&mut out, &event.name)?;
            put_name(&mut out, &event.payload)?;
        }

        Ok(ContractFingerprint(out.finalize().into()))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Contract, Dto, Event, GameApp, GameModule, Method, ModuleContext, Parameter, Service,
        ServiceError, ServiceEvent, abi,
    };
    use std::any::Any;

    fn shape(id: &str) -> Contract {
        let field = |name: &str, ty: &str| Parameter {
            name: name.into(),
            cs_type: ty.into(),
        };
        Contract {
            service_id: id.into(),
            version: 1,
            namespace: "SLForge.NegotiationTest".into(),
            class_name: "Negotiated".into(),
            dtos: vec![Dto {
                name: "Pair".into(),
                fields: vec![field("alpha", "int"), field("beta", "int")],
            }],
            enums: Vec::new(),
            methods: vec![Method {
                name: "mutate".into(),
                cs_name: "Mutate".into(),
                parameters: vec![field("pair", "Pair")],
                result: "Pair".into(),
            }],
            events: vec![Event {
                name: "changed".into(),
                cs_name: "Changed".into(),
                payload: "Pair".into(),
            }],
        }
    }

    struct Native(Contract);

    impl GameModule for Native {
        fn id(&self) -> &str {
            &self.0.service_id
        }
        fn version(&self) -> u32 {
            1
        }
        fn register(&self, cx: &mut ModuleContext<'_>) -> Result<(), String> {
            cx.register_service(
                self.0.clone(),
                Model {
                    id: self.id().into(),
                    calls: 0,
                    events: Vec::new(),
                },
            )
        }
    }

    struct Model {
        id: String,
        calls: u32,
        events: Vec<ServiceEvent>,
    }

    impl Service for Model {
        fn call(&mut self, _method: &str, args: &[u8]) -> Result<Vec<u8>, ServiceError> {
            let mut reader = abi::Reader::new(args);
            let alpha = reader.i32()?;
            let beta = reader.i32()?;
            reader.finish()?;
            self.calls += 1;
            let mut out = abi::Writer::default();
            out.i32(alpha + 1);
            out.i32(beta);
            self.events.push(ServiceEvent {
                service: self.id.clone(),
                version: 1,
                name: "changed".into(),
                payload: out.bytes().to_vec(),
            });
            Ok(out.into_bytes())
        }

        fn take_events(&mut self) -> Vec<ServiceEvent> {
            std::mem::take(&mut self.events)
        }

        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }

    const A: &str = "test.negotiated.a";
    const B: &str = "test.negotiated.b";
    const ARGS: [u8; 8] = [41, 0, 0, 0, 7, 0, 0, 0];
    const ANSWER: [u8; 8] = [42, 0, 0, 0, 7, 0, 0, 0];

    #[test]
    fn golden_fingerprint_rejects_same_version_same_width_reorder_before_dispatch() {
        let canonical = shape(A);
        let fingerprint = canonical.fingerprint().unwrap();
        // Produced by an independent SHA-256/struct.pack vector, not this implementation.
        assert_eq!(
            fingerprint.to_string(),
            "3fe6e828d2eb99baeab1619eeb0e04a10cdb442ca87d93b4caef1d0ce4964733"
        );
        let mut reordered = canonical.clone();
        reordered.dtos[0].fields.swap(0, 1);
        assert_ne!(reordered.fingerprint().unwrap(), fingerprint);

        let mut app = GameApp::default();
        app.register_module(&Native(canonical)).unwrap();
        let mismatched = app.bind_service(A, 1, reordered.fingerprint().unwrap());
        assert_eq!(mismatched.unwrap_err().code, "schema_mismatch");
        assert_eq!(app.service_mut::<Model>(A).unwrap().calls, 0);
        let bound = app.bind_service(A, 1, fingerprint).unwrap();
        assert_eq!(app.call_bound(&bound, "mutate", &ARGS).unwrap(), ANSWER);
        assert_eq!(app.service_mut::<Model>(A).unwrap().calls, 1);
    }

    #[test]
    fn fingerprints_ignore_declaration_discovery_and_managed_aliases() {
        let mut original = shape(A);
        original.methods.push(Method {
            name: "sample".into(),
            cs_name: "Sample".into(),
            parameters: Vec::new(),
            result: "Pair".into(),
        });
        let mut changed = original.clone();
        changed.namespace = "DifferentNamespace".into();
        changed.class_name = "DifferentClass".into();
        changed.methods.reverse();
        changed.methods[0].cs_name = "DifferentMethod".into();
        changed.events[0].cs_name = "DifferentEvent".into();
        assert_eq!(
            changed.fingerprint().unwrap(),
            original.fingerprint().unwrap()
        );
        changed.methods[0].result = "string".into();
        assert_ne!(
            changed.fingerprint().unwrap(),
            original.fingerprint().unwrap()
        );
    }

    #[test]
    fn retired_bindings_cannot_dispatch_or_deliver_buffered_events_to_a_replacement() {
        let contract = shape(A);
        let fingerprint = contract.fingerprint().unwrap();
        let mut app = GameApp::default();
        app.register_module(&Native(contract.clone())).unwrap();
        let g1 = app.bind_service(A, 1, fingerprint).unwrap();
        app.call_bound(&g1, "mutate", &ARGS).unwrap();
        let old = app.drain_stamped_events().pop().unwrap();
        assert_eq!(app.event_for(&g1, &old).unwrap().unwrap().payload, ANSWER);

        let b = shape(B);
        let other_fingerprint = b.fingerprint().unwrap();
        app.register_module(&Native(b)).unwrap();
        let other = app.bind_service(B, 1, other_fingerprint).unwrap();
        app.call_bound(&other, "mutate", &ARGS).unwrap();

        // Simulates the binding captured before queuing work and retained by a cache.
        let queued_binding = g1.clone();
        assert!(app.unregister_module(A));
        assert_eq!(
            app.check_binding(&queued_binding).unwrap_err().code,
            "stale_binding"
        );

        app.register_module(&Native(contract.clone())).unwrap();
        let g2 = app.bind_service(A, 1, fingerprint).unwrap();
        assert_eq!(
            app.call_bound(&queued_binding, "mutate", &ARGS)
                .unwrap_err()
                .code,
            "stale_binding"
        );
        assert_eq!(app.event_for(&g1, &old).unwrap_err().code, "stale_binding");
        assert!(app.event_for(&g2, &old).unwrap().is_none());
        assert_eq!(app.service_mut::<Model>(A).unwrap().calls, 0);
        assert_eq!(app.call_bound(&g2, "mutate", &ARGS).unwrap(), ANSWER);
        assert_eq!(app.call_bound(&other, "mutate", &ARGS).unwrap(), ANSWER);
        assert_eq!(app.service_mut::<Model>(B).unwrap().calls, 2);

        let fresh = app.drain_stamped_events();
        assert_eq!(
            fresh
                .iter()
                .filter(|e| app.event_for(&g2, e).unwrap().is_some())
                .count(),
            1
        );
        assert_eq!(
            fresh
                .iter()
                .filter(|e| app.event_for(&other, e).unwrap().is_some())
                .count(),
            2
        );

        let mut different_app = GameApp::default();
        different_app.register_module(&Native(contract)).unwrap();
        assert_eq!(
            different_app.check_binding(&g2).unwrap_err().code,
            "stale_binding"
        );
    }
}
