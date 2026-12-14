#include "SocietyCharacter.h"

#if WITH_DEV_AUTOMATION_TESTS

#include "Engine/World.h"
#include "GameFramework/PlayerController.h"
#include "GameFramework/WorldSettings.h"
#include "Misc/AutomationTest.h"
#include "Tests/AutomationCommon.h"

DEFINE_LATENT_AUTOMATION_COMMAND_FOUR_PARAMETER(FCheckSocietyFallRespawn,
    FAutomationTestBase*, Test, TWeakObjectPtr<APlayerController>, Player,
    TWeakObjectPtr<APawn>, FallenPawn, FVector, Start);
bool FCheckSocietyFallRespawn::Update()
{
    APawn* Pawn = Player.IsValid() ? Player->GetPawn() : nullptr;
    if ((!Pawn || Pawn == FallenPawn.Get()) && FPlatformTime::Seconds() - StartTime < 5.0)
    {
        return false;
    }
    if (Test->TestNotNull(TEXT("A playable pawn is possessed after crossing KillZ"), Cast<ASocietyCharacter>(Pawn)))
    {
        Test->TestTrue(TEXT("A new pawn was spawned"), Pawn != FallenPawn.Get());
        Test->TestTrue(TEXT("The player returned to the PlayerStart"),
            FVector::Dist(Pawn->GetActorLocation(), Start) < 40.0);
    }
    return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FSocietyFallRespawnTest, "Society.Traversal.FallRespawn",
    EAutomationTestFlags::ClientContext | EAutomationTestFlags::EngineFilter)

bool FSocietyFallRespawnTest::RunTest(const FString& Parameters)
{
    UWorld* World = AutomationCommon::GetAnyGameWorld();
    APlayerController* Player = World ? World->GetFirstPlayerController() : nullptr;
    ASocietyCharacter* Pawn = Player ? Cast<ASocietyCharacter>(Player->GetPawn()) : nullptr;
    if (!TestNotNull(TEXT("Start the test in a Society gameplay map"), Pawn))
    {
        return false;
    }
    FVector Start = Pawn->GetActorLocation();
    FVector Fall = Start;
    Fall.Z = World->GetWorldSettings()->KillZ - 200.0;
    Pawn->SetActorLocation(Fall, false, nullptr, ETeleportType::TeleportPhysics);
    ADD_LATENT_AUTOMATION_COMMAND(FCheckSocietyFallRespawn(this, Player, Pawn, Start));
    return true;
}

#endif
