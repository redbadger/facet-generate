using Facet.Runtime.Serde;

namespace Facet.Runtime.Bincode;

public interface IBincodeSerializable
{
    void Serialize(ISerializer serializer);
}
