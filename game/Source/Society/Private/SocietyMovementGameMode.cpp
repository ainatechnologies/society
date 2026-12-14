#include "SocietyMovementGameMode.h"
#include "SocietyCharacter.h"

#include "Components/DirectionalLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/DirectionalLight.h"
#include "Engine/StaticMesh.h"
#include "Engine/StaticMeshActor.h"
#include "Engine/World.h"
#include "GameFramework/PlayerController.h"
#include "GameFramework/PlayerStart.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Materials/MaterialInterface.h"
#include "Misc/PackageName.h"
#include "TimerManager.h"
#include "UObject/ConstructorHelpers.h"

ASocietyMovementGameMode::ASocietyMovementGameMode()
{
    DefaultPawnClass = ASocietyCharacter::StaticClass();
    static ConstructorHelpers::FObjectFinder<UStaticMesh> Cube(TEXT("/Engine/BasicShapes/Cube.Cube"));
    static ConstructorHelpers::FObjectFinder<UMaterialInterface> Material(
        TEXT("/Engine/BasicShapes/BasicShapeMaterial.BasicShapeMaterial"));
    BlockMesh = Cube.Object;
    BlockMaterial = Material.Object;
}

void ASocietyMovementGameMode::RespawnAfterFall(APlayerController* Player)
{
    const TWeakObjectPtr<APlayerController> PendingPlayer(Player);
    GetWorldTimerManager().SetTimerForNextTick(FTimerDelegate::CreateWeakLambda(this, [this, PendingPlayer]()
    {
        if (APlayerController* Controller = PendingPlayer.Get(); Controller && !Controller->GetPawn())
        {
            RestartPlayer(Controller);
        }
    }));
}

void ASocietyMovementGameMode::InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage)
{
    Super::InitGame(MapName, Options, ErrorMessage);
    const FString ShortMapName = FPackageName::GetShortName(GetWorld()->GetMapName());
    if (ShortMapName != TEXT("Entry") && !ShortMapName.EndsWith(TEXT("_Entry")))
    {
        return;
    }

    UWorld* World = GetWorld();
    const auto Block = [this, World](FVector Location, FVector Scale, FLinearColor Color,
        FRotator Rotation = FRotator::ZeroRotator)
    {
        if (AStaticMeshActor* Actor = World->SpawnActor<AStaticMeshActor>(Location, Rotation))
        {
            UStaticMeshComponent* Mesh = Actor->GetStaticMeshComponent();
            Mesh->SetMobility(EComponentMobility::Movable);
            Mesh->SetStaticMesh(BlockMesh);
            Mesh->SetWorldScale3D(Scale);
            Mesh->SetCollisionProfileName(TEXT("BlockAll"));
            if (BlockMaterial)
            {
                Mesh->SetMaterial(0, BlockMaterial);
                if (UMaterialInstanceDynamic* Material = Mesh->CreateDynamicMaterialInstance(0))
                {
                    Material->SetVectorParameterValue(TEXT("Color"), Color);
                }
            }
        }
    };

    const FLinearColor Asphalt(0.10f, 0.13f, 0.16f);
    const FLinearColor Paving(0.38f, 0.32f, 0.25f);
    const FLinearColor Plaster(0.62f, 0.43f, 0.26f);
    const FLinearColor BluePaint(0.10f, 0.25f, 0.28f);
    const FLinearColor Stripe(0.95f, 0.73f, 0.25f);

    World->SpawnActor<APlayerStart>(FVector(-1250.0, 0.0, 104.0), FRotator(-8.0, 0.0, 0.0));
    Block(FVector(0.0, 0.0, -30.0), FVector(44.0, 20.0, 0.6), Asphalt);
    for (const double Side : {-1.0, 1.0})
    {
        Block(FVector(0.0, Side * 550.0, -22.0), FVector(43.0, 2.5, 0.8), Paving);
        Block(FVector(0.0, Side * 975.0, 125.0), FVector(43.0, 0.5, 2.5), Plaster);
        for (int Index = 0; Index < 6; ++Index)
        {
            const double X = -1850.0 + Index * 740.0;
            const double Height = 3.4 + (Index % 3) * 0.7;
            Block(FVector(X, Side * 820.0, Height * 50.0), FVector(5.8, 3.0, Height), Plaster);
            Block(FVector(X + 125.0, Side * 666.0, 125.0), FVector(0.95, 0.10, 2.18), BluePaint);
            Block(FVector(X - 125.0, Side * 666.0, 232.0), FVector(1.45, 0.10, 0.85), BluePaint);
        }
    }
    for (int Index = -9; Index <= 9; ++Index)
    {
        Block(FVector(Index * 220.0, 0.0, 0.3), FVector(1.05, 0.055, 0.006), Stripe);
    }
    Block(FVector(-610.0, 342.0, 12.0), FVector(1.3, 1.8, 0.24), Paving);
    Block(FVector(-475.0, 342.0, 24.0), FVector(1.4, 1.8, 0.48), Paving);
    Block(FVector(350.0, 320.0, 27.0), FVector(2.5, 1.6, 0.15), Paving, FRotator(15.0, 0.0, 0.0));
    Block(FVector(540.0, 320.0, 24.0), FVector(1.38, 1.6, 0.48), Paving);
    Block(FVector(870.0, -325.0, 104.0), FVector(0.30, 1.65, 2.08), BluePaint);
    Block(FVector(1070.0, -325.0, 104.0), FVector(0.30, 1.65, 2.08), BluePaint);
    Block(FVector(970.0, -325.0, 225.0), FVector(2.3, 1.65, 0.34), BluePaint);
    Block(FVector(-2150.0, 0.0, 125.0), FVector(0.3, 20.0, 2.5), Plaster);
    Block(FVector(2150.0, 0.0, 125.0), FVector(0.3, 20.0, 2.5), Plaster);

    const auto Light = [World](FRotator Rotation, float Intensity, bool bShadows)
    {
        if (ADirectionalLight* Actor = World->SpawnActor<ADirectionalLight>(FVector::ZeroVector, Rotation))
        {
            ULightComponent* Component = Actor->GetLightComponent();
            Component->SetMobility(EComponentMobility::Movable);
            Component->SetIntensity(Intensity);
            Component->SetCastShadows(bShadows);
        }
    };
    Light(FRotator(-48.0, -35.0, 0.0), 3.0f, true);
    Light(FRotator(-50.0, 145.0, 0.0), 1.0f, false);
}
