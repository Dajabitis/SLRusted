# Firearm shot rejection audit (14.2.9)

The reference is the locally installed 14.2.9 release `Assembly-CSharp.dll`, checked with
ILSpy, and the locally extracted schema and firearm controllers. No game files are included
in this repository.

## Automatic shot path

1. The owner predicts a shot and sends an `AutosyncMessage` containing the item serial, item
   type and subcomponent payload. The automatic action command carries predicted magazine
   reserve, a correction version and backtrack data; it has no client-provided request ID.
2. `Session::on_autosync` and `Inventories::on_autosync_with_context` decode the message and
   check ownership. `Firearms::on_command_with_context` routes a held weapon's action by sync
   ID. The automatic action queues the decoded request; malformed backtrack floats are rejected.
3. During the equipped update, the queue is rate limited and old requests time out. The action
   checks cocked and bolt states and the reloader's busy state, then fires from the chamber or
   open-bolt magazine, or performs a dry fire. ADS and draw animation feed aiming and spread;
   they are not encoded in rejection code `2.1`.
4. Successful or dry shots receive an owner response containing correction version, cocked
   state and magazine delta. Timed-out requests receive both a response and a rejection;
   not-cocked, bolt-locked and busy requests receive a rejection. Shot effects are delivered to
   the appropriate owner or spectators through the item's Autosync RPCs.

The original client prints the two bytes from `RpcRejectionReason` separated by a dot. The
first byte `2` means `ModuleBusy`; the second is the busy module's sync ID. For the extracted
FSP-9 and most automatic firearms, sync ID `1` is the reloader. The A7's reloader is ID `2`;
therefore the second number must not be interpreted as a universal reloader constant. The
original checks other busy modules too, while the Rust automatic path currently models the
reloader job for this rejection.

## Confirmed differences fixed

- A reload request could start while a shot was already queued or the automatic action was
  cooling down. The next equipped update then rejected the queued shot because the new reload
  was busy. The original treats the queued or cooling action as busy when validating reloads;
  Rust now rejects that premature reload instead. The source of the reported client log's
  particular sequence still requires client and server traces.
- Pending automatic shots were discarded when the same inventory item was holstered and
  re-equipped. They now remain queued and can either fire or time out on re-equipping. Dropping
  the item clears the transient queue because the original destroys its inventory instance;
  pending shots cannot transfer to the pickup's next owner.
- A refused second reload/unload request used to send a stop RPC even while a reload was
  active. The client cleared its reloader state while the server kept the job; shots could then
  receive `ModuleBusy`. This is fixed for automatic firearms and the shotgun. The automatic
  action is also used by SCP-127. The original log does not identify a particular input
  sequence, so this is a reproduced cause, not proof of every reported rejection.
- Logicer's open-bolt unload animation has a magazine-removal event and no chamber-unload
  event. Its previous sequence selection fell back to immediate unloading. The extracted
  removal and stop events now control that sequence.
- E-11-SR magazine attachments select different reload states. A regression demonstrates that
  the extended magazine must use its own insertion and stop times. Direct terminal reload
  branches conditional on the magazine are now selected from the controller.

## Remaining verification

- Reload states with more complex transitions still use the existing approximation, including
  paths that transition into another reload-tagged state. Attachment, chamber and animation
  timing need comparison with the official client and server rather than assuming full parity.
- The original's `ItemPrimaryAction` blocker and all other busy modules need a complete parity
  audit; ownership, current item, and selected existing effect checks do not establish that
  every original blocker is covered.
- Extracted-data tests exercise automatic weapons, revolver, shotgun, disruptor and SCP-127;
  they do not replace client QA for all attachments, rapid inputs, cancellation, weapon switch,
  drop/pickup, reconnect and late join. The opt-in shot trace currently covers the automatic
  action, not the other action modules.
- A facility test fires an FSP-9 while walking without an FPC correction. The motor trace also
  shows expected corrections for its wall and impossible-movement scenarios. The reported
  teleports have not been reproduced, and no causal connection to firing or recoil is known.
  Enable `SLRUSTED_SHOT_TRACE=1` and `SLRUSTED_MOTOR_TRACE=1` together and compare connection
  and server time. The latter includes player positions.
- The reported `General Error` has not been attributed: no corresponding connection trace was
  available in this investigation.
