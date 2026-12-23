# Five ordinary authored Mirror identity envelopes (PB2)

The tool accepts only five previously validated Windows component source keys at build 27538155. It reads two SHA-pinned Unity serialized files and six explicitly pinned publicly distributed runtime references (no game assembly, woven serialization methods, auth, connection, network traffic, alternate format fallback or automatic assembly directory walk). It asks TypeTreeGeneratorAPI for one ordinary Mirror.NetworkIdentity definition, requires the pinned names/order/types of its nine fields, splices UnityPy's native four-field MonoBehaviour header for the actual asset version, then requires exact byte consumption and checks both PPtrs against the independently parsed native head, the owned GameObject and the exact MonoScript class. The standard UInt8 enabled prefix needs padding before the script reference. Without the proper native header even the nominally successful managed tree read gives the wrong script PPtr.

Run locally in the versioned Python environment with UnityPy 1.25.0 and TypeTreeGeneratorAPI 0.0.10:

    python -I -B authored_mirror_five.py PB2_REFERENCE V3_ORDINARY_WORLD46_JSON NEW_PRIVATE_OUTPUT
    python -I -B test_authored_mirror_five.py -v

These are authored prefab copies, not shipped Linux path IDs, runtime registered asset IDs, network object IDs, serialized initial states, ordered behaviour slots, spawned templates, input to the full runtime, or a full world certificate. Repeating an authored AssetID across different owned objects is not an alias resolution. The stock run, time and platform of any subsequent runtime comparison must be recorded separately. No stock data or original assets are checked in.
