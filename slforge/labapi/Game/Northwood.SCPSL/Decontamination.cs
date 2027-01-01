namespace LightContainmentZoneDecontamination;

public class DecontaminationController : Mirror.NetworkBehaviour
{
    public enum DecontaminationStatus : byte { None, Disabled, Forced }

    internal DecontaminationController() { }
}
