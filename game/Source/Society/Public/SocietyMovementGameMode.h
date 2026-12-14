#pragma once

#include "CoreMinimal.h"
#include "GameFramework/GameModeBase.h"
#include "SocietyMovementGameMode.generated.h"

class UMaterialInterface;
class UStaticMesh;

UCLASS()
class SOCIETY_API ASocietyMovementGameMode : public AGameModeBase
{
    GENERATED_BODY()

public:
    ASocietyMovementGameMode();
    virtual void InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage) override;
    void RespawnAfterFall(APlayerController* Player);

private:
    UPROPERTY()
    TObjectPtr<UStaticMesh> BlockMesh;

    UPROPERTY()
    TObjectPtr<UMaterialInterface> BlockMaterial;
};
