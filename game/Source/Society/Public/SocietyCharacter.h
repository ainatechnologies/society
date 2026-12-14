#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Character.h"
#include "SocietyCharacter.generated.h"

class UCameraComponent;
class UEnhancedInputLocalPlayerSubsystem;
class UInputAction;
class UInputMappingContext;
class USceneComponent;
class USpringArmComponent;
struct FInputActionValue;

UCLASS()
class SOCIETY_API ASocietyCharacter : public ACharacter
{
    GENERATED_BODY()

public:
    ASocietyCharacter();
    virtual void Tick(float DeltaSeconds) override;
    virtual void CalcCamera(float DeltaTime, FMinimalViewInfo& OutResult) override;
    virtual void PawnClientRestart() override;
    virtual void UnPossessed() override;
    virtual void FellOutOfWorld(const UDamageType& DamageType) override;

protected:
    virtual void BeginPlay() override;
    virtual void EndPlay(const EEndPlayReason::Type EndPlayReason) override;
    virtual void SetupPlayerInputComponent(UInputComponent* PlayerInputComponent) override;

private:
    void CreateTraversalMappings();
    void RemoveTraversalMappings();
    void Move(const FInputActionValue& Value);
    void StopMoving();
    void LookMouse(const FInputActionValue& Value);
    void LookGamepad(const FInputActionValue& Value);
    void ApplyLook(FVector2D Degrees);
    void StartSprint();
    void StopSprint();
    void ToggleWalk();
    void UpdateGait();
    void UpdateCamera(float DeltaSeconds, float GroundSpeed);
    void UpdateProxyGait(float DeltaSeconds, float GroundSpeed);

    UPROPERTY(VisibleAnywhere, Category = "Camera")
    TObjectPtr<USpringArmComponent> CameraArm;

    UPROPERTY(VisibleAnywhere, Category = "Camera")
    TObjectPtr<UCameraComponent> Camera;

    UPROPERTY()
    TObjectPtr<USceneComponent> LeftHip;
    UPROPERTY()
    TObjectPtr<USceneComponent> RightHip;
    UPROPERTY()
    TObjectPtr<USceneComponent> LeftShoulder;
    UPROPERTY()
    TObjectPtr<USceneComponent> RightShoulder;

    UPROPERTY(Transient)
    TObjectPtr<UInputMappingContext> TraversalMapping;
    UPROPERTY(Transient)
    TObjectPtr<UInputAction> MoveAction;
    UPROPERTY(Transient)
    TObjectPtr<UInputAction> MouseLookAction;
    UPROPERTY(Transient)
    TObjectPtr<UInputAction> GamepadLookAction;
    UPROPERTY(Transient)
    TObjectPtr<UInputAction> SprintAction;
    UPROPERTY(Transient)
    TObjectPtr<UInputAction> WalkAction;
    UPROPERTY(Transient)
    TObjectPtr<UInputAction> JumpAction;

    TWeakObjectPtr<UEnhancedInputLocalPlayerSubsystem> TraversalSubsystem;
    FVector2D MoveIntent = FVector2D::ZeroVector;
    float TimeSinceLook = 0.0f;
    float GaitPhase = 0.0f;
    float GaitAmplitude = 0.0f;
    bool bWalking = false;
    bool bSprinting = false;
};
