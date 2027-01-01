import Other
import Serde

public struct Child: Hashable, Equatable, Sendable {
    public var external: Other.OtherParent

    public init(external: Other.OtherParent) {
        self.external = external
    }

    public func serialize<S: Serializer>(serializer: S) throws {
        try serializer.increase_container_depth()
        try self.external.serialize(serializer: serializer)
        try serializer.decrease_container_depth()
    }

    public func bincodeSerialize() throws -> [UInt8] {
        let serializer = BincodeSerializer.init();
        try self.serialize(serializer: serializer)
        return serializer.get_bytes()
    }

    public static func deserialize<D: Deserializer>(deserializer: D) throws -> Child {
        try deserializer.increase_container_depth()
        let external = try Other.OtherParent.deserialize(deserializer: deserializer)
        try deserializer.decrease_container_depth()
        return Child(external: external)
    }

    public static func bincodeDeserialize(input: [UInt8]) throws -> Child {
        let deserializer = BincodeDeserializer.init(input: input);
        let obj = try deserialize(deserializer: deserializer)
        if deserializer.get_buffer_offset() < input.count {
            throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
        }
        return obj
    }
}

indirect public enum Parent: Hashable, Equatable, Sendable {
    case child(Child)

    public func serialize<S: Serializer>(serializer: S) throws {
        try serializer.increase_container_depth()
        switch self {
        case .child(let x):
            try serializer.serialize_variant_index(value: 0)
            try x.serialize(serializer: serializer)
        }
        try serializer.decrease_container_depth()
    }

    public func bincodeSerialize() throws -> [UInt8] {
        let serializer = BincodeSerializer.init();
        try self.serialize(serializer: serializer)
        return serializer.get_bytes()
    }

    public static func deserialize<D: Deserializer>(deserializer: D) throws -> Parent {
        let index = try deserializer.deserialize_variant_index()
        try deserializer.increase_container_depth()
        switch index {
        case 0:
            let x = try Child.deserialize(deserializer: deserializer)
            try deserializer.decrease_container_depth()
            return .child(x)
        default: throw DeserializationError.invalidInput(issue: "Unknown variant index for Parent: \(index)")
        }
    }

    public static func bincodeDeserialize(input: [UInt8]) throws -> Parent {
        let deserializer = BincodeDeserializer.init(input: input);
        let obj = try deserialize(deserializer: deserializer)
        if deserializer.get_buffer_offset() < input.count {
            throw DeserializationError.invalidInput(issue: "Some input bytes were not read")
        }
        return obj
    }
}
