# SCP-953 PB2 authored pose export

The original grapple_rig.py describes the legacy rigid-body model. PB2 uses a different authored pose model. Do not copy or manufacture a grapple-rig-v2.json for it.

Generate the separate private pose metadata using the exact local PB2 reference, via either entry point:

    python -B tools/asset-extract/extract.py <SCPSL_Data> <fresh-directory> grapple-pose-pb2

    python -I -B tools/asset-extract/grapple_pose_pb2.py <SCPSL_Data> <fresh-directory>/grapple-pose-pb2-v1.json

The exporter pins the exact PB2 resource and assembly fingerprint, checks the build and validates author-owned transform hierarchies. It writes no mesh/animation clips, raw assemblies or network/security data.

The resulting file is authored pose metadata, not a replacement for the legacy eleven-rigidbody fixture. The PB2 terminal pose implementation loads this file together with the separate attachment binding inventory. Keep both versions' fixtures and evidence separate.

The PB2 root-motion primitive from d7abf155 is retained separately in sl-game/src/scp953/pb2_pose.rs, with measured public Unity transform regression inputs. It does not substitute for actual animation sampling: the authored attachment chain is a bind pose, not a time series. The PB2 runtime uses the validated constant model-relative binding, the existing owner model offsets and scale, and the measured pose primitive. The legacy eleven-body path remains separate. Live client animation and ragdoll parity still require manual gameplay acceptance.

## Attacker attachment binding inventory

    python -I -B tools/asset-extract/extract.py <SCPSL_Data> <fresh-directory> grapple-attachment-pb2

This writes `grapple-attachment-pb2-v1.json`. The exporter resolves the actual Pounce transform hierarchy and the model-root Animator's controller, checks every clip reference, maps the compiled Transform bindings to unique real paths and reconciles the compiled curve counts. It rejects ambiguous or missing bindings, animated attachment ancestors, direct curves, events, automatic root motion and unsupported clip motion rather than assuming a bind pose.

For the exact pinned PB2, 44 references resolve to 36 unique clips and 208 hierarchy transforms. None of the clip bindings targets the attachment or its ancestors. The exported model-relative transform therefore remains constant across the serialized clips. This is stronger evidence than guessing a path hash; there is no need to synthesize repeated clip-local samples. The model's actual world transform, procedural offsets, eligibility, and terminal lifecycle must still be supplied by the runtime. No full humanoid animation reconstruction or client test is claimed. Keep the output private and outside Git.
