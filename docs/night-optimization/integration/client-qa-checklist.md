# Official client QA — not yet performed

The owner runs the official 14.2.9 client. Build the intended integration commit
in this checkout, verify the executable's identity, and use a separate test
configuration and port. For local offline testing, start the server from the
checkout with `target/release/slrusted.exe --offline --bind 127.0.0.1 --port 7777`
and connect an offline client to `127.0.0.1:7777`. Stop the server through its
console with `quit`. The owner controls the client and server processes.

Record commit, data version, server and client logs, exact actions and observed
outcomes. Do not include keys or extracted game files in reports. Exercise:

1. Tesla activation, damage and the previously reported crash; verify the victim.
2. Tutorial to Chaos/NTF role transitions; capture role diagnostics on failure.
3. Animator/IK hitboxes, yaw near walls and corners, and shooting.
4. OH-58D motion and animated colliders, wave trigger, late join and restart.
5. SCP-018 audio, radius, trajectory and `_lastSafeOrigin`, including elevator doors.
6. Doors, elevators, generators and decontamination through round restart.
7. Inventory, item use and object replication, including disconnect and reconnect.

Every item is pending until actually checked. Bot and fixture results are not
official-client acceptance.
