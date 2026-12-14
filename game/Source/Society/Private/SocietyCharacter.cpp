#include "SocietyCharacter.h"
#include "SocietyMovementGameMode.h"
#include "SocietyTraversal.h"

#include "Animation/AnimInstance.h"
#include "Camera/CameraComponent.h"
#include "Components/CapsuleComponent.h"
#include "Components/SkeletalMeshComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/LocalPlayer.h"
#include "Engine/SkeletalMesh.h"
#include "Engine/StaticMesh.h"
#include "Engine/World.h"
#include "EnhancedInputComponent.h"
#include "EnhancedInputSubsystems.h"
#include "GameFramework/CharacterMovementComponent.h"
#include "GameFramework/PlayerController.h"
#include "GameFramework/SpringArmComponent.h"
#include "InputAction.h"
#include "InputActionValue.h"
#include "InputCoreTypes.h"
#include "InputMappingContext.h"
#include "InputModifiers.h"
#include "UObject/ConstructorHelpers.h"

ASocietyCharacter::ASocietyCharacter()
{
    PrimaryActorTick.bCanEverTick = true;
    GetCapsuleComponent()->InitCapsuleSize(34.0f, 92.0f);
    bUseControllerRotationPitch = false;
    bUseControllerRotationYaw = false;
    bUseControllerRotationRoll = false;

    UCharacterMovementComponent* Movement = GetCharacterMovement();
    Movement->bOrientRotationToMovement = true;
    Movement->RotationRate = FRotator(0.0f, 460.0f, 0.0f);
    Movement->MaxWalkSpeed = SocietyTraversal::JogSpeed;
    Movement->MinAnalogWalkSpeed = 80.0f;
    Movement->MaxAcceleration = 1800.0f;
    Movement->BrakingDecelerationWalking = 1550.0f;
    Movement->GroundFriction = 7.0f;
    Movement->bUseSeparateBrakingFriction = true;
    Movement->BrakingFriction = 2.0f;
    Movement->BrakingFrictionFactor = 1.0f;
    Movement->MaxStepHeight = 34.0f;
    Movement->SetWalkableFloorAngle(44.0f);
    Movement->JumpZVelocity = 440.0f;
    Movement->AirControl = 0.32f;

    CameraArm = CreateDefaultSubobject<USpringArmComponent>(TEXT("CameraArm"));
    CameraArm->SetupAttachment(RootComponent);
    CameraArm->TargetOffset = FVector(0.0, 0.0, 58.0);
    CameraArm->SocketOffset = FVector(0.0, 48.0, 12.0);
    CameraArm->bUsePawnControlRotation = true;
    CameraArm->bInheritRoll = false;
    CameraArm->bDoCollisionTest = true;
    CameraArm->ProbeChannel = ECC_Camera;
    CameraArm->ProbeSize = 14.0f;
    CameraArm->bEnableCameraLag = true;
    CameraArm->CameraLagSpeed = 13.0f;
    CameraArm->CameraLagMaxDistance = 45.0f;
    CameraArm->bEnableCameraRotationLag = true;
    CameraArm->CameraRotationLagSpeed = 21.0f;
    CameraArm->bUseCameraLagSubstepping = true;

    const SocietyTraversal::FCameraTargets IdleCamera = SocietyTraversal::CameraTargets(0.0f);
    CameraArm->TargetArmLength = IdleCamera.ArmLength;
    Camera = CreateDefaultSubobject<UCameraComponent>(TEXT("Camera"));
    Camera->SetupAttachment(CameraArm, USpringArmComponent::SocketName);
    Camera->SetFieldOfView(IdleCamera.FieldOfView);

    static ConstructorHelpers::FObjectFinder<USkeletalMesh> Manny(
        TEXT("/Game/Characters/Mannequins/Meshes/SKM_Manny_Simple.SKM_Manny_Simple"));
    static ConstructorHelpers::FClassFinder<UAnimInstance> Locomotion(
        TEXT("/Game/Characters/Mannequins/Anims/Unarmed/ABP_Unarmed"));
    if (Manny.Succeeded() && Locomotion.Succeeded())
    {
        GetMesh()->SetSkeletalMeshAsset(Manny.Object);
        GetMesh()->SetRelativeLocation(FVector(0.0, 0.0, -GetCapsuleComponent()->GetUnscaledCapsuleHalfHeight()));
        GetMesh()->SetRelativeRotation(FRotator(0.0, -90.0, 0.0));
        GetMesh()->SetAnimInstanceClass(Locomotion.Class);
        return;
    }

    static ConstructorHelpers::FObjectFinder<UStaticMesh> Cube(TEXT("/Engine/BasicShapes/Cube.Cube"));
    static ConstructorHelpers::FObjectFinder<UStaticMesh> Sphere(TEXT("/Engine/BasicShapes/Sphere.Sphere"));
    const auto AddPart = [this](const TCHAR* Name, USceneComponent* Parent, UStaticMesh* PartMesh,
        const FVector& Position, const FVector& Scale)
    {
        UStaticMeshComponent* Part = CreateDefaultSubobject<UStaticMeshComponent>(FName(Name));
        Part->SetupAttachment(Parent);
        Part->SetStaticMesh(PartMesh);
        Part->SetRelativeLocation(Position);
        Part->SetRelativeScale3D(Scale);
        Part->SetCollisionEnabled(ECollisionEnabled::NoCollision);
    };
    const auto AddJoint = [this](const TCHAR* Name, const FVector& Position)
    {
        USceneComponent* Joint = CreateDefaultSubobject<USceneComponent>(FName(Name));
        Joint->SetupAttachment(RootComponent);
        Joint->SetRelativeLocation(Position);
        return Joint;
    };
    LeftHip = AddJoint(TEXT("LeftHip"), FVector(0.0, -10.0, -14.0));
    RightHip = AddJoint(TEXT("RightHip"), FVector(0.0, 10.0, -14.0));
    LeftShoulder = AddJoint(TEXT("LeftShoulder"), FVector(0.0, -23.0, 36.0));
    RightShoulder = AddJoint(TEXT("RightShoulder"), FVector(0.0, 23.0, 36.0));
    AddPart(TEXT("Torso"), RootComponent, Cube.Object, FVector(0.0, 0.0, 15.0), FVector(0.25, 0.35, 0.53));
    AddPart(TEXT("Head"), RootComponent, Sphere.Object, FVector(0.0, 0.0, 61.0), FVector(0.25, 0.26, 0.29));
    AddPart(TEXT("Visor"), RootComponent, Cube.Object, FVector(12.0, 0.0, 63.0), FVector(0.08, 0.20, 0.06));
    AddPart(TEXT("LeftLeg"), LeftHip, Cube.Object, FVector(0.0, 0.0, -35.0), FVector(0.15, 0.15, 0.70));
    AddPart(TEXT("RightLeg"), RightHip, Cube.Object, FVector(0.0, 0.0, -35.0), FVector(0.15, 0.15, 0.70));
    AddPart(TEXT("LeftArm"), LeftShoulder, Cube.Object, FVector(0.0, 0.0, -22.0), FVector(0.12, 0.12, 0.47));
    AddPart(TEXT("RightArm"), RightShoulder, Cube.Object, FVector(0.0, 0.0, -22.0), FVector(0.12, 0.12, 0.47));
}

void ASocietyCharacter::CalcCamera(float DeltaTime, FMinimalViewInfo& OutResult)
{
    Super::CalcCamera(DeltaTime, OutResult);
    if (!Camera->IsActive() || !CameraArm->IsCollisionFixApplied())
    {
        if (IsLocallyControlled())
        {
            GetMesh()->SetCustomPrimitiveDataFloat(0, 0.0f);
        }
        return;
    }

    const AController* CameraController = GetController();
    const double ControlYaw = CameraController ? CameraController->GetControlRotation().Yaw : OutResult.Rotation.Yaw;
    const FRotationMatrix YawBasis(FRotator(0.0, ControlYaw, 0.0));
    const FVector Forward = YawBasis.GetUnitAxis(EAxis::X);
    const float RearClearance = FVector::DotProduct(GetActorLocation() - OutResult.Location, Forward);
    const float Alpha = SocietyTraversal::ObstructedCameraOffset(RearClearance);
    if (Alpha <= 0.0f)
    {
        if (IsLocallyControlled())
        {
            GetMesh()->SetCustomPrimitiveDataFloat(0, 0.0f);
        }
        return;
    }

    const FVector ArmOrigin = CameraArm->GetComponentLocation() + CameraArm->TargetOffset;
    const FVector Right = YawBasis.GetUnitAxis(EAxis::Y);
    const double ShoulderDelta = FMath::Max(0.0, 44.0 - FVector::DotProduct(OutResult.Location - GetActorLocation(), Right));
    const FVector ShoulderView = OutResult.Location
        + (Right * ShoulderDelta + FVector::UpVector * 9.0) * Alpha;
    FHitResult Hit;
    if (GetWorld()->SweepSingleByChannel(Hit, ArmOrigin, ShoulderView, FQuat::Identity,
        CameraArm->ProbeChannel, FCollisionShape::MakeSphere(CameraArm->ProbeSize),
        FCollisionQueryParams(SCENE_QUERY_STAT(ObstructedTraversalCamera), false, this)))
    {
        if (!Hit.bStartPenetrating)
        {
            OutResult.Location = Hit.Location;
        }
    }
    else
    {
        OutResult.Location = ShoulderView;
    }

    const FVector UpperBody = GetActorLocation() + FVector::UpVector * SocietyTraversal::CameraAimHeight;
    const FVector ToUpperBody = UpperBody - OutResult.Location;
    const auto Aim = SocietyTraversal::ObstructedCameraAim(ControlYaw, OutResult.Rotation.Yaw, OutResult.Rotation.Pitch,
        ToUpperBody.Z, FVector::DotProduct(ToUpperBody, Forward), Alpha);
    OutResult.Rotation.Pitch = Aim.Pitch;
    OutResult.Rotation.Yaw = Aim.Yaw;
    OutResult.FOV += 26.0f * Alpha;
    OutResult.OffCenterProjectionOffset.X -= 0.36 * Alpha;

    if (IsLocallyControlled())
    {
        const UCapsuleComponent* Capsule = GetCapsuleComponent();
        const double Radius = Capsule->GetScaledCapsuleRadius();
        const double SegmentHalfLength = Capsule->GetScaledCapsuleHalfHeight() - Radius;
        const FVector Center = Capsule->GetComponentLocation();
        const FVector Segment = Capsule->GetUpVector() * SegmentHalfLength;
        const FVector Nearest = FMath::ClosestPointOnSegment(OutResult.Location, Center - Segment, Center + Segment);
        GetMesh()->SetCustomPrimitiveDataFloat(0, SocietyTraversal::CameraMeshFade(
            FVector::Distance(OutResult.Location, Nearest) - Radius));
    }
}

void ASocietyCharacter::FellOutOfWorld(const UDamageType& DamageType)
{
    if (APlayerController* Player = Cast<APlayerController>(GetController()))
    {
        if (ASocietyMovementGameMode* GameMode = GetWorld()->GetAuthGameMode<ASocietyMovementGameMode>())
        {
            GameMode->RespawnAfterFall(Player);
        }
    }
    Super::FellOutOfWorld(DamageType);
}

void ASocietyCharacter::BeginPlay()
{
    Super::BeginPlay();
    CameraArm->AddTickPrerequisiteActor(this);
}

void ASocietyCharacter::EndPlay(const EEndPlayReason::Type EndPlayReason)
{
    RemoveTraversalMappings();
    Super::EndPlay(EndPlayReason);
}

void ASocietyCharacter::PawnClientRestart()
{
    Super::PawnClientRestart();
    RemoveTraversalMappings();
    const APlayerController* PlayerController = Cast<APlayerController>(GetController());
    ULocalPlayer* LocalPlayer = PlayerController ? PlayerController->GetLocalPlayer() : nullptr;
    if (UEnhancedInputLocalPlayerSubsystem* Subsystem =
        ULocalPlayer::GetSubsystem<UEnhancedInputLocalPlayerSubsystem>(LocalPlayer))
    {
        CreateTraversalMappings();
        Subsystem->AddMappingContext(TraversalMapping, 0);
        TraversalSubsystem = Subsystem;
    }
}

void ASocietyCharacter::UnPossessed()
{
    RemoveTraversalMappings();
    Super::UnPossessed();
}

void ASocietyCharacter::RemoveTraversalMappings()
{
    if (UEnhancedInputLocalPlayerSubsystem* Subsystem = TraversalSubsystem.Get())
    {
        Subsystem->RemoveMappingContext(TraversalMapping);
    }
    TraversalSubsystem.Reset();
    StopMoving();
    StopSprint();
}

void ASocietyCharacter::CreateTraversalMappings()
{
    if (TraversalMapping)
    {
        return;
    }

    TraversalMapping = NewObject<UInputMappingContext>(this);
    const auto CreateAction = [this](EInputActionValueType ValueType)
    {
        UInputAction* Action = NewObject<UInputAction>(this);
        Action->ValueType = ValueType;
        return Action;
    };
    MoveAction = CreateAction(EInputActionValueType::Axis2D);
    MoveAction->AccumulationBehavior = EInputActionAccumulationBehavior::Cumulative;
    MouseLookAction = CreateAction(EInputActionValueType::Axis2D);
    GamepadLookAction = CreateAction(EInputActionValueType::Axis2D);
    SprintAction = CreateAction(EInputActionValueType::Boolean);
    WalkAction = CreateAction(EInputActionValueType::Boolean);
    JumpAction = CreateAction(EInputActionValueType::Boolean);

    const auto MapMoveKey = [this](const FKey& Key, bool bForwardAxis, bool bNegative)
    {
        FEnhancedActionKeyMapping& Mapping = TraversalMapping->MapKey(MoveAction, Key);
        if (bNegative)
        {
            Mapping.Modifiers.Add(NewObject<UInputModifierNegate>(TraversalMapping));
        }
        if (bForwardAxis)
        {
            UInputModifierSwizzleAxis* Swizzle = NewObject<UInputModifierSwizzleAxis>(TraversalMapping);
            Swizzle->Order = EInputAxisSwizzle::YXZ;
            Mapping.Modifiers.Add(Swizzle);
        }
    };
    const auto MapStick = [this](const UInputAction* Action, const FKey& Key, float Threshold)
    {
        FEnhancedActionKeyMapping& Mapping = TraversalMapping->MapKey(Action, Key);
        UInputModifierDeadZone* DeadZone = NewObject<UInputModifierDeadZone>(TraversalMapping);
        DeadZone->Type = EDeadZoneType::Radial;
        DeadZone->LowerThreshold = Threshold;
        Mapping.Modifiers.Add(DeadZone);
    };

    MapMoveKey(EKeys::W, true, false);
    MapMoveKey(EKeys::S, true, true);
    MapMoveKey(EKeys::D, false, false);
    MapMoveKey(EKeys::A, false, true);
    MapStick(MoveAction, EKeys::Gamepad_Left2D, 0.15f);
    MapStick(GamepadLookAction, EKeys::Gamepad_Right2D, 0.18f);
    TraversalMapping->MapKey(MouseLookAction, EKeys::Mouse2D);
    TraversalMapping->MapKey(SprintAction, EKeys::LeftShift);
    TraversalMapping->MapKey(SprintAction, EKeys::Gamepad_LeftThumbstick);
    TraversalMapping->MapKey(WalkAction, EKeys::CapsLock);
    TraversalMapping->MapKey(WalkAction, EKeys::Gamepad_RightThumbstick);
    TraversalMapping->MapKey(JumpAction, EKeys::SpaceBar);
    TraversalMapping->MapKey(JumpAction, EKeys::Gamepad_FaceButton_Bottom);
}

void ASocietyCharacter::SetupPlayerInputComponent(UInputComponent* PlayerInputComponent)
{
    Super::SetupPlayerInputComponent(PlayerInputComponent);
    UEnhancedInputComponent* Input = Cast<UEnhancedInputComponent>(PlayerInputComponent);
    if (!ensure(Input))
    {
        return;
    }

    CreateTraversalMappings();
    Input->BindAction(MoveAction, ETriggerEvent::Triggered, this, &ASocietyCharacter::Move);
    Input->BindAction(MoveAction, ETriggerEvent::Completed, this, &ASocietyCharacter::StopMoving);
    Input->BindAction(MoveAction, ETriggerEvent::Canceled, this, &ASocietyCharacter::StopMoving);
    Input->BindAction(MouseLookAction, ETriggerEvent::Triggered, this, &ASocietyCharacter::LookMouse);
    Input->BindAction(GamepadLookAction, ETriggerEvent::Triggered, this, &ASocietyCharacter::LookGamepad);
    Input->BindAction(SprintAction, ETriggerEvent::Started, this, &ASocietyCharacter::StartSprint);
    Input->BindAction(SprintAction, ETriggerEvent::Completed, this, &ASocietyCharacter::StopSprint);
    Input->BindAction(SprintAction, ETriggerEvent::Canceled, this, &ASocietyCharacter::StopSprint);
    Input->BindAction(WalkAction, ETriggerEvent::Started, this, &ASocietyCharacter::ToggleWalk);
    Input->BindAction(JumpAction, ETriggerEvent::Started, this, &ACharacter::Jump);
    Input->BindAction(JumpAction, ETriggerEvent::Completed, this, &ACharacter::StopJumping);
    Input->BindAction(JumpAction, ETriggerEvent::Canceled, this, &ACharacter::StopJumping);
}

void ASocietyCharacter::Move(const FInputActionValue& Value)
{
    MoveIntent = Value.Get<FVector2D>();
    if (MoveIntent.SizeSquared() > 1.0)
    {
        MoveIntent.Normalize();
    }
    if (const AController* MovementController = GetController())
    {
        const FRotator YawOnly(0.0, MovementController->GetControlRotation().Yaw, 0.0);
        const FRotationMatrix CameraAxes(YawOnly);
        AddMovementInput(CameraAxes.GetUnitAxis(EAxis::X), MoveIntent.Y);
        AddMovementInput(CameraAxes.GetUnitAxis(EAxis::Y), MoveIntent.X);
    }
}

void ASocietyCharacter::StopMoving()
{
    MoveIntent = FVector2D::ZeroVector;
}

void ASocietyCharacter::LookMouse(const FInputActionValue& Value)
{
    ApplyLook(Value.Get<FVector2D>() * 0.12);
}

void ASocietyCharacter::LookGamepad(const FInputActionValue& Value)
{
    const FVector2D Stick = Value.Get<FVector2D>();
    const float Step = GetWorld()->GetDeltaSeconds();
    ApplyLook(FVector2D(Stick.X * 190.0, Stick.Y * 135.0) * Step);
}

void ASocietyCharacter::ApplyLook(FVector2D Degrees)
{
    TimeSinceLook = 0.0f;
    AddControllerYawInput(Degrees.X);
    AddControllerPitchInput(Degrees.Y);
}

void ASocietyCharacter::StartSprint()
{
    bSprinting = true;
    UpdateGait();
}

void ASocietyCharacter::StopSprint()
{
    bSprinting = false;
    UpdateGait();
}

void ASocietyCharacter::ToggleWalk()
{
    bWalking = !bWalking;
    UpdateGait();
}

void ASocietyCharacter::UpdateGait()
{
    GetCharacterMovement()->MaxWalkSpeed = SocietyTraversal::GaitSpeed(bWalking, bSprinting);
}

void ASocietyCharacter::Tick(float DeltaSeconds)
{
    Super::Tick(DeltaSeconds);
    const float GroundSpeed = static_cast<float>(GetVelocity().Size2D());
    if (IsLocallyControlled())
    {
        UpdateCamera(DeltaSeconds, GroundSpeed);
    }
    if (LeftHip)
    {
        UpdateProxyGait(DeltaSeconds, GroundSpeed);
    }
}

void ASocietyCharacter::UpdateCamera(float DeltaSeconds, float GroundSpeed)
{
    const SocietyTraversal::FCameraTargets Targets = SocietyTraversal::CameraTargets(GroundSpeed);
    CameraArm->TargetArmLength = FMath::FInterpTo(CameraArm->TargetArmLength, Targets.ArmLength, DeltaSeconds, 4.0f);
    Camera->SetFieldOfView(FMath::FInterpTo(Camera->FieldOfView, Targets.FieldOfView, DeltaSeconds, 4.0f));

    TimeSinceLook = FMath::Min(TimeSinceLook + DeltaSeconds, SocietyTraversal::LookGraceSeconds + 1.0f);
    if (AController* CameraController = GetController(); CameraController && SocietyTraversal::CanRecenter(
        TimeSinceLook, GetCharacterMovement()->IsMovingOnGround(), MoveIntent.Y, MoveIntent.X))
    {
        FRotator ViewRotation = CameraController->GetControlRotation();
        const double YawError = FMath::FindDeltaAngleDegrees(ViewRotation.Yaw, GetActorRotation().Yaw);
        if (FMath::Abs(YawError) > 1.0)
        {
            const double Blend = 1.0 - FMath::Exp(-2.0 * DeltaSeconds);
            const double MaxStep = 80.0 * DeltaSeconds;
            ViewRotation.Yaw = FRotator::NormalizeAxis(
                ViewRotation.Yaw + FMath::Clamp(YawError * Blend, -MaxStep, MaxStep));
            CameraController->SetControlRotation(ViewRotation);
        }
    }
}

void ASocietyCharacter::UpdateProxyGait(float DeltaSeconds, float GroundSpeed)
{
    const float SpeedRatio = FMath::Clamp(GroundSpeed / SocietyTraversal::RunSpeed, 0.0f, 1.0f);
    const float TargetAmplitude = GetCharacterMovement()->IsMovingOnGround() ? 36.0f * SpeedRatio : 0.0f;
    GaitAmplitude = FMath::FInterpTo(GaitAmplitude, TargetAmplitude, DeltaSeconds, 10.0f);
    GaitPhase = FMath::Fmod(GaitPhase + DeltaSeconds * (6.0f + 13.0f * SpeedRatio),
        2.0f * static_cast<float>(UE_PI));
    const float Swing = FMath::Sin(GaitPhase) * GaitAmplitude;
    LeftHip->SetRelativeRotation(FRotator(Swing, 0.0, 0.0));
    RightHip->SetRelativeRotation(FRotator(-Swing, 0.0, 0.0));
    LeftShoulder->SetRelativeRotation(FRotator(-Swing * 0.75f, 0.0, 0.0));
    RightShoulder->SetRelativeRotation(FRotator(Swing * 0.75f, 0.0, 0.0));
}
