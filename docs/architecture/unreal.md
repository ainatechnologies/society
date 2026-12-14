# Unreal Engine client

`game/Society.uproject` is a UE 5.9 C++ movement prototype. The client owns input, camera, animation and
collision; [engine contracts v1](../contracts/engine-contracts.md) reserve persistent state for the headless
simulation. The prototype has no simulation integration or persistent state.

## Windows GPU setup

1. On a Devin Windows GPU machine, pin the NVIDIA setup action in the blueprint's `initialize` section.
   Its Windows default is GRID **596.86**:

   ```yaml
   initialize:
     - uses: github.com/CognitionAI/actions/setup-nvidia-driver@962affd4b68d6c7e605227a296f56c7a98989e22
   ```

   For a session-only setup, clone [CognitionAI/actions](https://github.com/CognitionAI/actions) and run
   the same pinned revision from an elevated shell in that clone:

   ```powershell
   git switch --detach 962affd4b68d6c7e605227a296f56c7a98989e22
   if ($LASTEXITCODE -ne 0) { throw 'Could not check out the pinned NVIDIA action' }
   node .\setup-nvidia-driver\dist\index.js
   ```

   Verify with:

   ```powershell
   nvidia-smi --query-gpu=name,driver_version,driver_model.current,memory.total --format=csv
   ```

   The Windows Server 2022 session reported a Tesla T4, driver 596.86, WDDM, and 15360 MiB.
2. Epic's [Visual Studio setup guide](https://dev.epicgames.com/documentation/en-us/unreal-engine/setting-up-visual-studio-development-environment-for-cplusplus-projects-in-unreal-engine)
   recommends VS 2026 for current general development. The session has Visual Studio 2022 Build Tools
   17.14, MSVC v143 x64/x86 and Windows SDK 10.0.26100.0; UnrealBuildTool 5.9 detected this toolchain.
   The official [VS 2022 bootstrapper](https://aka.ms/vs/17/release/vs_BuildTools.exe) installed that setup
   silently as follows:

   ```powershell
   $components = @(
       '--quiet', '--wait', '--norestart', '--nocache',
       '--add', 'Microsoft.VisualStudio.Workload.VCTools',
       '--add', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64',
       '--add', 'Microsoft.VisualStudio.Component.Windows11SDK.26100',
       '--add', 'Microsoft.VisualStudio.Workload.ManagedDesktopBuildTools',
       '--add', 'Microsoft.Net.Component.4.8.TargetingPack'
   )
   Start-Process .\vs_BuildTools.exe -ArgumentList $components -Wait -PassThru
   & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 Microsoft.VisualStudio.Component.Windows11SDK.26100 -property installationPath
   ```

   Install the [.NET 8 SDK](https://dotnet.microsoft.com/download/dotnet/8.0) for standalone .NET tooling
   and verify it with `dotnet --list-sdks`. The UE scripts select their bundled SDK for UnrealBuildTool and
   AutomationTool.
3. Install the [Epic Games Launcher](https://www.unrealengine.com/en-US/download). The account owner must
   sign in on the GPU desktop and review the Unreal Engine EULA. In the new Launcher, use **Develop →
   Install Unreal Engine** to install **5.9.x** with core components and Windows support; omit optional
   non-Windows targets if disk space is tight. For character authoring, choose **Develop → Unreal Engine
   5.9 → … → Manage modules and plugins**, enable **MetaHuman Creator core data**, and apply **Modify**
   with Unreal Editor closed. Verify that `Engine\Binaries\Win64\UnrealEditor.exe` exists.
   The engine selection lives in `game/Society.uproject`'s `EngineAssociation`; both targets use the
   selected engine's latest include order.

## Build, launch and package

From the repository root in PowerShell; set `$ue` to the installed engine folder:

```powershell
$ue = Join-Path $env:USERPROFILE 'Epic Games\UE_5.9'
$project = (Resolve-Path .\game\Society.uproject).Path

# Build.bat invokes UnrealBuildTool using the engine's toolchain.
& "$ue\Engine\Build\BatchFiles\Build.bat" SocietyEditor Win64 Development "-Project=$project" -WaitMutex
& "$ue\Engine\Build\BatchFiles\Build.bat" Society Win64 Development "-Project=$project" -WaitMutex

# Play Canal Lane standalone, using the editor executable.
& "$ue\Engine\Binaries\Win64\UnrealEditor.exe" $project /Game/Nahrabad/CanalLane -game -dx12 -log -windowed -ResX=1280 -ResY=720

# Build a self-contained Win64 Development package.
$archive = Join-Path (Resolve-Path .\game).Path 'Saved\Packages'
& "$ue\Engine\Build\BatchFiles\RunUAT.bat" BuildCookRun "-project=$project" -noP4 -targetplatform=Win64 -clientconfig=Development -build -cook '-map=/Game/Nahrabad/CanalLane+/Game/Nahrabad/CanalCafeDusk+/Engine/Maps/Entry' -stage -pak -package -archive "-archivedirectory=$archive" -unattended -utf8output
& "$archive\Windows\Society.exe" -dx12 -log -windowed -ResX=1280 -ResY=720
```

The default map is Canal Lane, imported with Interchange from `assets/blender/nahrabad_street.glb`
and its authored collision GLB. It uses player-blocking map boundaries, a low warm sun, sky
atmosphere and volumetric fog. The separately authored dusk interior is available as
`/Game/Nahrabad/CanalCafeDusk`. On Windows the maps target D3D12 and Shader Model 6 for Nanite
and Lumen. Pull Git LFS content before building.

The stand-in hero is UE 5.9's Manny and the template's unarmed locomotion animation blueprint.
The original generated test street is still available by passing `/Engine/Maps/Entry` on launch.
It has steps, a ramp, and an archway; a primitive avatar remains available if Manny's assets are absent.

| Action | Keyboard/mouse | Gamepad |
| --- | --- | --- |
| Move | WASD | Left stick |
| Look | Mouse | Right stick |
| Run (hold) | Left Shift | Left stick click |
| Toggle walk / jog | Caps Lock | Right stick click |
| Jump | Space | Bottom face button |

For a playtest, check stop/start and reversal, all three gaits, the curb and ramp, and jump/landing. Move
near a wall or through the archway to exercise camera collision; at speed, look for the camera to pull back
and widen gradually. After looking away, let go of look and movement to see the camera ease back behind the
character. It should not auto-centre while moving sideways or backwards. In a Development build,
run `Automation RunTests Society.Traversal.FallRespawn` in the console after loading a gameplay map
to check that crossing KillZ creates a new pawn at the start.

## Checks without UE

From a VS x64 Developer PowerShell at the repository root:

```powershell
New-Item -ItemType Directory -Force .\game\Intermediate | Out-Null
cl.exe /nologo /std:c++17 /EHsc /W4 /Igame\Source\Society\Public /Fogame\Intermediate\TraversalTests.obj /Fegame\Intermediate\TraversalTests.exe game\Tests\TraversalTests.cpp
& .\game\Intermediate\TraversalTests.exe
```

The standalone checks cover gait selection, the speed-to-camera curve, and the recenter gates. They do not
verify Unreal compilation, Enhanced Input dispatch, camera feel, rendering, or packaging.
