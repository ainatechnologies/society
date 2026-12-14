#include "SocietyTraversal.h"

#include <cstdlib>
#include <iostream>

using namespace SocietyTraversal;

int main()
{
    static_assert(WalkSpeed < JogSpeed && JogSpeed < RunSpeed);
    static_assert(GaitSpeed(false, false) == JogSpeed);
    static_assert(GaitSpeed(true, false) == WalkSpeed);
    static_assert(GaitSpeed(false, true) == RunSpeed);
    static_assert(GaitSpeed(true, true) == RunSpeed);

    constexpr FCameraTargets Idle = CameraTargets(0.0f);
    constexpr FCameraTargets Half = CameraTargets(RunSpeed / 2.0f);
    constexpr FCameraTargets Jog = CameraTargets(JogSpeed);
    constexpr FCameraTargets Run = CameraTargets(RunSpeed);
    static_assert(Idle.ArmLength == 350.0f && Idle.FieldOfView == 82.0f);
    static_assert(Half.ArmLength == 387.5f && Half.FieldOfView == 86.0f);
    static_assert(Jog.ArmLength > Half.ArmLength && Jog.ArmLength < Run.ArmLength);
    static_assert(Jog.FieldOfView > Half.FieldOfView && Jog.FieldOfView < Run.FieldOfView);
    static_assert(Run.ArmLength == 425.0f && Run.FieldOfView == 90.0f);
    static_assert(CameraTargets(-1.0f).ArmLength == Idle.ArmLength);
    static_assert(CameraTargets(RunSpeed * 2.0f).FieldOfView == Run.FieldOfView);
    static_assert(ObstructedCameraOffset(350.0f) == 0.0f);
    static_assert(ObstructedCameraOffset(82.5f) == 0.5f);
    static_assert(ObstructedCameraOffset(25.0f) == 1.0f);
    static_assert(ObstructedCameraOffset(-20.0f) == 1.0f);

    constexpr double CompressedHeightDelta = -88.0;
    const double CompressedPitch = ObstructedCameraPitch(CompressedHeightDelta, 66.0);
    if (std::abs(CompressedPitch - (-53.130102)) > 0.01 ||
        std::abs(ObstructedCameraPitch(CompressedHeightDelta, 0.0) - (-90.0)) > 0.01)
    {
        std::cerr << "Obstructed camera does not aim down at the upper body.\n";
        return EXIT_FAILURE;
    }

    const auto WallAim = ObstructedCameraAim(-90.0, -45.0, 0.0, CompressedHeightDelta, 66.0, 1.0);
    const auto PartialWallAim = ObstructedCameraAim(-175.0, 175.0, -10.0, CompressedHeightDelta, 66.0, 0.5);
    if (WallAim.Yaw != -90.0 || PartialWallAim.Yaw != 180.0 ||
        WallAim.Pitch != -23.0 || PartialWallAim.Pitch != -21.5 ||
        ObstructedCameraAim(-90.0, -90.0, -8.0, -88.0, 0.0, 1.0).Pitch != -31.0)
    {
        std::cerr << "Wall camera must blend toward movement yaw along the shortest arc.\n";
        return EXIT_FAILURE;
    }

    static_assert(CameraMeshFade(-1.0) == 1.0f);
    static_assert(CameraMeshFade(0.0) == 1.0f);
    static_assert(CameraMeshFade(8.0) == 0.5f);
    static_assert(CameraMeshFade(16.0) == 0.0f);

    const auto YawAtClearance = [](float Clearance)
    {
        return ObstructedCameraAim(-90.0, -45.0, 0.0, -88.0, Clearance,
            ObstructedCameraOffset(Clearance)).Yaw;
    };
    if (YawAtClearance(140.0f) != -45.0 || YawAtClearance(140.01f) != -45.0 ||
        std::abs(YawAtClearance(139.99f) - YawAtClearance(140.01f)) > 0.001)
    {
        std::cerr << "Wall camera yaw must be continuous at the clearance threshold.\n";
        return EXIT_FAILURE;
    }

    static_assert(!CanRecenter(LookGraceSeconds - 0.01f, true, 0.0f, 0.0f));
    static_assert(CanRecenter(LookGraceSeconds, true, 0.0f, 0.0f));
    static_assert(CanRecenter(LookGraceSeconds, true, -0.0005f, 0.0005f));
    static_assert(CanRecenter(LookGraceSeconds, true, 1.0f, 0.0f));
    static_assert(CanRecenter(LookGraceSeconds, true, 0.8f, 0.1f));
    static_assert(!CanRecenter(LookGraceSeconds, false, 1.0f, 0.0f));
    static_assert(!CanRecenter(LookGraceSeconds, true, -1.0f, 0.0f));
    static_assert(!CanRecenter(LookGraceSeconds, true, -0.05f, 0.0f));
    static_assert(!CanRecenter(LookGraceSeconds, true, 0.0f, 0.05f));
    static_assert(!CanRecenter(LookGraceSeconds, true, 0.0f, -0.05f));
    static_assert(!CanRecenter(LookGraceSeconds, true, 1.0f, 0.8f));
    std::cout << "Traversal checks passed (gait, camera targets, recenter gating).\n";
}
