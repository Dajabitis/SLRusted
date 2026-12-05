# Original-client Alpha acceptance

Start the Alpha offline on loopback using the installation guide. As the
tester, launch an offline SCP:SL 14.2.9 client and Direct Connect to
`127.0.0.1:7777` or the port configured for this test. Use a second client
for replication checks. Record the server `--version`, OS, map seed,
commands, expected and observed behavior, and relevant sanitized logs.

- [ ] Direct Connect, role assignment and initial map replication.
- [ ] Walking, sprinting, jumping, crouching and collisions around doors and ledges.
- [ ] Hitboxes, shooting, projectiles, damage and death or spectator transition.
- [ ] Inventory give, equip, use, pickup and drop.
- [ ] SCP roles, including SCP-3114 disguise, SCP-106 movement and SCP-079 controls.
- [ ] SCP-018 bounces, sounds, flight damage, fuse and late-join view.
- [ ] SCP-939 footstep and item ripples, voice and Mimicry playback.
- [ ] SCP-244 effects and SCP-914 item or player processing.
- [ ] Elevators, doors, decontamination, CASSIE and respawn waves.
- [ ] Remote Admin permission failures and authorized commands.
- [ ] Multiple clients, proximity and intercom voice, late join and reconnect.
- [ ] Round restart and clean console `quit`.

## Server administration and extensions

- Start from a clean writable directory and confirm both port-specific configs
  and the shared SLForge root are created. Repeat on Windows and Linux.
- Copy a port configuration and its share directories across platforms. Check
  first-line keys with BOM and CRLF, permissions, lists, then live gameplay reload.
- Enable the .NET 8 host with trusted fixtures in both scopes. Check declared
  dependency order, preservation of an edited settings file and clean shutdown.
- Test the disabled host with no .NET available. Leave dynamic native module
  tests pending until a module loader exists.
