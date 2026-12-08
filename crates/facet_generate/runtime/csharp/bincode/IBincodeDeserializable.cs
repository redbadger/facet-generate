using Facet.Runtime.Serde;

namespace Facet.Runtime.Bincode;

public interface IBincodeDeserializable<T>
{
    static abstract T Deserialize(IDeserializer deserializer);
}
