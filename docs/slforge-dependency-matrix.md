# Initial source dependency observations

This is an initial source inspection, not a compatibility certification.

| Project | Target in project file | Observed dependencies | Status |
|---|---|---|---|
| AnacondaFullRP | .NET Framework 4.8.1 | LabAPI, EXILED, Harmony, Unity and game assemblies | UNSUPPORTED; no compatibility build or execution |
| ProjectMERO Optimazier | .NET Framework 4.8.1 | LabAPI, Harmony, Mirror and game assemblies | UNSUPPORTED; no compatibility build or execution |
| RaCustomMenu LabAPI | .NET Framework 4.8.1 | LabAPI and game dependencies | UNSUPPORTED; no compatibility build or execution |
| RaCustomMenu EXILED | .NET Framework 4.8 | EXILED, LabAPI and game dependencies | UNSUPPORTED; no compatibility build or execution |
| AnacondaWardrobe | .NET Framework 4.8.1 | LabAPI, Harmony, Mirror and game assemblies | UNSUPPORTED; no compatibility build or execution |

Project reference versions and files currently present at their hint paths can differ. Do not
silently unify them. A complete method-level dependency and patch audit remains outstanding.
The local EXILED source's shared build properties specify `net48`, version `9.15.0` and
Harmony `2.2.2`. This alone does not establish which game build those sources support.
