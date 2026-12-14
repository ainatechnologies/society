#pragma once

#include <algorithm>
#include <cmath>

namespace SocietyTraversal
{
    inline constexpr float WalkSpeed = 180.0f;
    inline constexpr float JogSpeed = 430.0f;
    inline constexpr float RunSpeed = 650.0f;
    inline constexpr float LookGraceSeconds = 1.35f;
    inline constexpr float CameraAimHeight = 72.0f;
    inline constexpr double MaxObstructionPitchDown = 23.0;

    constexpr float GaitSpeed(bool bWalk, bool bSprint)
    {
        return bSprint ? RunSpeed : (bWalk ? WalkSpeed : JogSpeed);
    }

    struct FCameraTargets
    {
        float ArmLength;
        float FieldOfView;
    };

    constexpr FCameraTargets CameraTargets(float GroundSpeed)
    {
        const float Alpha = std::clamp(GroundSpeed / RunSpeed, 0.0f, 1.0f);
        const float Eased = Alpha * Alpha * (3.0f - 2.0f * Alpha);
        return {350.0f + 75.0f * Eased, 82.0f + 8.0f * Eased};
    }

    constexpr float ObstructedCameraOffset(float RearClearance)
    {
        const float Alpha = std::clamp((140.0f - RearClearance) / 115.0f, 0.0f, 1.0f);
        return Alpha * Alpha * (3.0f - 2.0f * Alpha);
    }

    inline double ObstructedCameraPitch(double HeightToUpperBody, double HorizontalDistance)
    {
        return std::atan2(HeightToUpperBody, HorizontalDistance) * (180.0 / 3.14159265358979323846);
    }

    struct FObstructedCameraAim
    {
        double Yaw;
        double Pitch;
    };

    inline FObstructedCameraAim ObstructedCameraAim(double ControlYaw, double ViewYaw, double ViewPitch,
        double HeightToUpperBody, double ForwardToUpperBody, double Alpha)
    {
        const double AimPitch = ObstructedCameraPitch(HeightToUpperBody, std::max(0.0, ForwardToUpperBody));
        const double YawDelta = std::remainder(ControlYaw - ViewYaw, 360.0);
        const double PitchDelta = std::clamp(AimPitch - ViewPitch, -MaxObstructionPitchDown, 0.0);
        return {ViewYaw + YawDelta * Alpha, ViewPitch + PitchDelta * Alpha};
    }

    constexpr float CameraMeshFade(double CapsuleClearance)
    {
        return static_cast<float>(std::clamp((16.0 - CapsuleClearance) / 16.0, 0.0, 1.0));
    }

    constexpr bool CanRecenter(float TimeSinceLook, bool bGrounded, float Forward, float Right)
    {
        const bool bIdle = Forward * Forward + Right * Right <= 0.001f * 0.001f;
        const bool bMostlyForward = Forward > 0.45f && Right > -0.2f && Right < 0.2f;
        return TimeSinceLook >= LookGraceSeconds && bGrounded && (bIdle || bMostlyForward);
    }
}
