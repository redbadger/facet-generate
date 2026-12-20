use std::collections::HashMap;

use facet::Facet;

use crate as fg;
use crate::{
    error::Error,
    reflect,
    reflection::{RegistryBuilder, format::Namespace},
};

// Tests type-level namespace annotation: `#[facet(fg::namespace = "ns")] struct Type { ... }`
// This sets the namespace context for all fields within the type, propagating to nested types.
#[test]
fn nested_namespaced_structs() {
    mod one {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        pub struct GrandChild {
            field: String,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "one")]
        pub struct Child {
            child: GrandChild,
        }
    }
    mod two {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(fg::namespace = "two")]
        pub struct Child {
            field: String,
        }
    }

    #[derive(Facet)]
    struct Parent {
        one: one::Child,
        two: two::Child,
    }

    let registry = reflect!(Parent).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Parent
    : STRUCT:
        - - one:
              - TYPENAME:
                  namespace:
                    NAMED: one
                  name: Child
              - []
          - two:
              - TYPENAME:
                  namespace:
                    NAMED: two
                  name: Child
              - []
        - []
    ? namespace:
        NAMED: one
      name: Child
    : STRUCT:
        - - child:
              - TYPENAME:
                  namespace:
                    NAMED: one
                  name: GrandChild
              - []
        - []
    ? namespace:
        NAMED: one
      name: GrandChild
    : STRUCT:
        - - field:
              - STR
              - []
        - []
    ? namespace:
        NAMED: two
      name: Child
    : STRUCT:
        - - field:
              - STR
              - []
        - []
    ");
}

#[test]
fn nested_namespaced_enums() {
    mod one {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[repr(C)]
        #[allow(unused)]
        pub enum GrandChild {
            None,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "one")]
        #[repr(C)]
        #[allow(unused)]
        pub enum Child {
            Data(GrandChild),
        }
    }
    mod two {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(fg::namespace = "two")]
        #[repr(C)]
        #[allow(unused)]
        pub enum Child {
            Data(String),
        }
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Parent {
        One(one::Child),
        Two(two::Child),
    }

    let registry = reflect!(Parent).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Parent
    : ENUM:
        - 0:
            One:
              - NEWTYPE:
                  TYPENAME:
                    namespace:
                      NAMED: one
                    name: Child
              - []
          1:
            Two:
              - NEWTYPE:
                  TYPENAME:
                    namespace:
                      NAMED: two
                    name: Child
              - []
        - EXTERNAL
        - []
    ? namespace:
        NAMED: one
      name: Child
    : ENUM:
        - 0:
            Data:
              - NEWTYPE:
                  TYPENAME:
                    namespace:
                      NAMED: one
                    name: GrandChild
              - []
        - EXTERNAL
        - []
    ? namespace:
        NAMED: one
      name: GrandChild
    : ENUM:
        - 0:
            None:
              - UNIT
              - []
        - EXTERNAL
        - []
    ? namespace:
        NAMED: two
      name: Child
    : ENUM:
        - 0:
            Data:
              - NEWTYPE: STR
              - []
        - EXTERNAL
        - []
    ");
}

#[test]
fn nested_namespaced_renamed_structs() {
    mod one {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(rename = "GrandKid")]
        pub struct GrandChild {
            field: String,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "one")]
        #[facet(rename = "Kid")]
        pub struct Child {
            child: GrandChild,
        }
    }
    mod two {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(fg::namespace = "two")]
        #[facet(rename = "Kid")]
        pub struct Child {
            field: String,
        }
    }

    #[derive(Facet)]
    struct Parent {
        one: one::Child,
        two: two::Child,
    }

    let registry = reflect!(Parent).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Parent
    : STRUCT:
        - - one:
              - TYPENAME:
                  namespace:
                    NAMED: one
                  name: Kid
              - []
          - two:
              - TYPENAME:
                  namespace:
                    NAMED: two
                  name: Kid
              - []
        - []
    ? namespace:
        NAMED: one
      name: GrandKid
    : STRUCT:
        - - field:
              - STR
              - []
        - []
    ? namespace:
        NAMED: one
      name: Kid
    : STRUCT:
        - - child:
              - TYPENAME:
                  namespace:
                    NAMED: one
                  name: GrandKid
              - []
        - []
    ? namespace:
        NAMED: two
      name: Kid
    : STRUCT:
        - - field:
              - STR
              - []
        - []
    ");
}

#[test]
fn namespaced_collections() {
    #[derive(Facet)]
    #[facet(fg::namespace = "api")]
    pub struct User {
        id: String,
        name: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "api")]
    pub struct Group {
        users: Vec<User>,
    }

    #[derive(Facet)]
    struct Response {
        users: Vec<User>,
        user_arrays: [User; 5],
        optional_user: Option<User>,
        groups: Vec<Group>,
    }

    let registry = reflect!(Response).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Response
    : STRUCT:
        - - users:
              - SEQ:
                  TYPENAME:
                    namespace:
                      NAMED: api
                    name: User
              - []
          - user_arrays:
              - TUPLEARRAY:
                  CONTENT:
                    TYPENAME:
                      namespace:
                        NAMED: api
                      name: User
                  SIZE: 5
              - []
          - optional_user:
              - OPTION:
                  TYPENAME:
                    namespace:
                      NAMED: api
                    name: User
              - []
          - groups:
              - SEQ:
                  TYPENAME:
                    namespace:
                      NAMED: api
                    name: Group
              - []
        - []
    ? namespace:
        NAMED: api
      name: Group
    : STRUCT:
        - - users:
              - SEQ:
                  TYPENAME:
                    namespace:
                      NAMED: api
                    name: User
              - []
        - []
    ? namespace:
        NAMED: api
      name: User
    : STRUCT:
        - - id:
              - STR
              - []
          - name:
              - STR
              - []
        - []
    ");
}

#[test]
fn namespaced_maps() {
    mod models {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet, Clone, Hash, Eq, PartialEq)]
        #[facet(fg::namespace = "models")]
        pub struct UserId(String);

        #[derive(Facet)]
        #[facet(fg::namespace = "models")]
        pub struct UserProfile {
            name: String,
            active: bool,
        }
    }

    #[derive(Facet)]
    struct Database {
        user_profiles: HashMap<models::UserId, models::UserProfile>,
        user_counts: HashMap<String, u32>,
    }

    let registry = reflect!(Database).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Database
    : STRUCT:
        - - user_profiles:
              - MAP:
                  KEY:
                    TYPENAME:
                      namespace:
                        NAMED: models
                      name: UserId
                  VALUE:
                    TYPENAME:
                      namespace:
                        NAMED: models
                      name: UserProfile
              - []
          - user_counts:
              - MAP:
                  KEY: STR
                  VALUE: U32
              - []
        - []
    ? namespace:
        NAMED: models
      name: UserId
    : NEWTYPESTRUCT:
        - STR
        - []
    ? namespace:
        NAMED: models
      name: UserProfile
    : STRUCT:
        - - name:
              - STR
              - []
          - active:
              - BOOL
              - []
        - []
    ");
}

#[test]
#[allow(clippy::too_many_lines)]
fn complex_namespaced_enums() {
    mod events {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(fg::namespace = "events")]
        pub struct UserData {
            id: String,
            email: String,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "events")]
        pub struct SystemData {
            timestamp: u64,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "events")]
        #[repr(C)]
        #[allow(unused)]
        #[allow(clippy::enum_variant_names)]
        pub enum Event {
            UserCreated(UserData),
            UserUpdated { old: UserData, new: UserData },
            SystemEvent(SystemData),
            Simple,
        }
    }

    #[derive(Facet)]
    struct EventLog {
        events: Vec<events::Event>,
    }

    let registry = reflect!(EventLog).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: EventLog
    : STRUCT:
        - - events:
              - SEQ:
                  TYPENAME:
                    namespace:
                      NAMED: events
                    name: Event
              - []
        - []
    ? namespace:
        NAMED: events
      name: Event
    : ENUM:
        - 0:
            UserCreated:
              - NEWTYPE:
                  TYPENAME:
                    namespace:
                      NAMED: events
                    name: UserData
              - []
          1:
            UserUpdated:
              - STRUCT:
                  - old:
                      - TYPENAME:
                          namespace:
                            NAMED: events
                          name: UserData
                      - []
                  - new:
                      - TYPENAME:
                          namespace:
                            NAMED: events
                          name: UserData
                      - []
              - []
          2:
            SystemEvent:
              - NEWTYPE:
                  TYPENAME:
                    namespace:
                      NAMED: events
                    name: SystemData
              - []
          3:
            Simple:
              - UNIT
              - []
        - EXTERNAL
        - []
    ? namespace:
        NAMED: events
      name: SystemData
    : STRUCT:
        - - timestamp:
              - U64
              - []
        - []
    ? namespace:
        NAMED: events
      name: UserData
    : STRUCT:
        - - id:
              - STR
              - []
          - email:
              - STR
              - []
        - []
    ");
}

#[test]
fn namespaced_transparent_structs() {
    #[derive(Facet, Clone)]
    #[facet(fg::namespace = "wrappers")]
    pub struct UserId(String);

    #[derive(Facet)]
    #[facet(fg::namespace = "wrappers")]
    #[facet(transparent)]
    pub struct TransparentWrapper(UserId);

    #[derive(Facet)]
    struct Container {
        direct_id: UserId,
        wrapped_id: TransparentWrapper,
    }

    let registry = reflect!(Container).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Container
    : STRUCT:
        - - direct_id:
              - TYPENAME:
                  namespace:
                    NAMED: wrappers
                  name: UserId
              - []
          - wrapped_id:
              - TYPENAME:
                  namespace:
                    NAMED: wrappers
                  name: UserId
              - []
        - []
    ? namespace:
        NAMED: wrappers
      name: UserId
    : NEWTYPESTRUCT:
        - STR
        - []
    ");
}

#[test]
fn cross_namespace_references() {
    #[derive(Facet)]
    #[facet(fg::namespace = "entities")]
    struct Entity {
        id: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "api")]
    struct Request {
        entity: Entity,
        metadata: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "storage")]
    struct Record {
        entity: Entity,
        request: Request,
    }

    #[derive(Facet)]
    struct System {
        records: Vec<Record>,
    }

    let registry = reflect!(System).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: System
    : STRUCT:
        - - records:
              - SEQ:
                  TYPENAME:
                    namespace:
                      NAMED: storage
                    name: Record
              - []
        - []
    ? namespace:
        NAMED: api
      name: Request
    : STRUCT:
        - - entity:
              - TYPENAME:
                  namespace:
                    NAMED: entities
                  name: Entity
              - []
          - metadata:
              - STR
              - []
        - []
    ? namespace:
        NAMED: entities
      name: Entity
    : STRUCT:
        - - id:
              - STR
              - []
        - []
    ? namespace:
        NAMED: storage
      name: Record
    : STRUCT:
        - - entity:
              - TYPENAME:
                  namespace:
                    NAMED: entities
                  name: Entity
              - []
          - request:
              - TYPENAME:
                  namespace:
                    NAMED: api
                  name: Request
              - []
        - []
    ");
}

#[test]
fn namespace_with_byte_attributes() {
    mod data {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(fg::namespace = "data")]
        pub struct BinaryData {
            #[facet(fg::bytes)]
            content: Vec<u8>,
            #[facet(fg::bytes)]
            header: &'static [u8],
            metadata: String,
        }
    }

    #[derive(Facet)]
    struct Document {
        binary: data::BinaryData,
    }

    let registry = reflect!(Document).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Document
    : STRUCT:
        - - binary:
              - TYPENAME:
                  namespace:
                    NAMED: data
                  name: BinaryData
              - []
        - []
    ? namespace:
        NAMED: data
      name: BinaryData
    : STRUCT:
        - - content:
              - BYTES
              - []
          - header:
              - BYTES
              - []
          - metadata:
              - STR
              - []
        - []
    ");
}

#[test]
fn invalid_namespace_identifier() {
    #[derive(Facet)]
    #[facet(fg::namespace = "x.y")]
    pub struct MyStruct {
        value: String,
    }

    let err = reflect!(MyStruct).unwrap_err();

    insta::assert_snapshot!(
        err,
        @r#"the namespace "x.y" of `MyStruct` is not a valid identifier. A namespace starts with a letter or `_`, and has only letters, digits and `_` after that"#
    );
}

#[test]
fn transparent_struct_explicit_namespace() {
    // Test transparent structs with explicit namespace annotations
    mod wrappers {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet, Clone)]
        pub struct UserId(String);

        #[derive(Facet)]
        #[facet(fg::namespace = "wrappers")]
        #[facet(transparent)]
        pub struct TransparentWrapper(UserId);
    }

    #[derive(Facet)]
    struct Container {
        wrapped_id: wrappers::TransparentWrapper,
    }

    let registry = reflect!(Container).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Container
    : STRUCT:
        - - wrapped_id:
              - TYPENAME:
                  namespace:
                    NAMED: wrappers
                  name: UserId
              - []
        - []
    ? namespace:
        NAMED: wrappers
      name: UserId
    : NEWTYPESTRUCT:
        - STR
        - []
    ");
}

#[test]
#[allow(clippy::too_many_lines)]
fn explicit_namespace_declarations() {
    mod api_example {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(fg::namespace = "api")]
        pub struct User {
            id: String,
            name: String,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "api")]
        pub struct Group {
            users: Vec<User>,
        }
    }

    mod events_example {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(fg::namespace = "events")]
        pub struct UserData {
            id: String,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "events")]
        pub struct SystemData {
            timestamp: u64,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "events")]
        #[repr(C)]
        #[allow(unused)]
        pub enum Event {
            UserCreated(UserData),
            SystemEvent(SystemData),
        }
    }

    #[derive(Facet)]
    struct ApiContainer {
        #[facet(rename = "user")]
        user: api_example::User,
        group: api_example::Group,
    }

    #[derive(Facet)]
    struct RootUser {
        id: String,
        name: String,
    }

    #[derive(Facet)]
    struct RootGroup {
        users: Vec<RootUser>,
    }

    #[derive(Facet)]
    struct RootContainer {
        api_data: ApiContainer,
        event: events_example::Event,
        efficient: RootGroup,
    }

    let registry = reflect!(RootContainer).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: ApiContainer
    : STRUCT:
        - - user:
              - TYPENAME:
                  namespace:
                    NAMED: api
                  name: User
              - []
          - group:
              - TYPENAME:
                  namespace:
                    NAMED: api
                  name: Group
              - []
        - []
    ? namespace: ROOT
      name: RootContainer
    : STRUCT:
        - - api_data:
              - TYPENAME:
                  namespace: ROOT
                  name: ApiContainer
              - []
          - event:
              - TYPENAME:
                  namespace:
                    NAMED: events
                  name: Event
              - []
          - efficient:
              - TYPENAME:
                  namespace: ROOT
                  name: RootGroup
              - []
        - []
    ? namespace: ROOT
      name: RootGroup
    : STRUCT:
        - - users:
              - SEQ:
                  TYPENAME:
                    namespace: ROOT
                    name: RootUser
              - []
        - []
    ? namespace: ROOT
      name: RootUser
    : STRUCT:
        - - id:
              - STR
              - []
          - name:
              - STR
              - []
        - []
    ? namespace:
        NAMED: api
      name: Group
    : STRUCT:
        - - users:
              - SEQ:
                  TYPENAME:
                    namespace:
                      NAMED: api
                    name: User
              - []
        - []
    ? namespace:
        NAMED: api
      name: User
    : STRUCT:
        - - id:
              - STR
              - []
          - name:
              - STR
              - []
        - []
    ? namespace:
        NAMED: events
      name: Event
    : ENUM:
        - 0:
            UserCreated:
              - NEWTYPE:
                  TYPENAME:
                    namespace:
                      NAMED: events
                    name: UserData
              - []
          1:
            SystemEvent:
              - NEWTYPE:
                  TYPENAME:
                    namespace:
                      NAMED: events
                    name: SystemData
              - []
        - EXTERNAL
        - []
    ? namespace:
        NAMED: events
      name: SystemData
    : STRUCT:
        - - timestamp:
              - U64
              - []
        - []
    ? namespace:
        NAMED: events
      name: UserData
    : STRUCT:
        - - id:
              - STR
              - []
        - []
    ");
}

#[test]
fn collections_with_explicit_namespace() {
    // Test that types in collections go to root namespace when no explicit namespace is given
    #[derive(Facet)]
    struct UnnamedUser {
        name: String,
    }

    #[derive(Facet)]
    struct UnnamedRole {
        permissions: Vec<String>,
    }

    // Container with explicit namespace
    #[derive(Facet)]
    #[facet(fg::namespace = "system")]
    struct UserManager {
        users: Vec<UnnamedUser>,
        admins: [UnnamedUser; 2],
        optional_user: Option<UnnamedUser>,
        role_map: HashMap<String, UnnamedRole>,
        nested_lists: Vec<Vec<UnnamedUser>>,
    }

    let registry = reflect!(UserManager).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace:
        NAMED: system
      name: UnnamedRole
    : STRUCT:
        - - permissions:
              - SEQ: STR
              - []
        - []
    ? namespace:
        NAMED: system
      name: UnnamedUser
    : STRUCT:
        - - name:
              - STR
              - []
        - []
    ? namespace:
        NAMED: system
      name: UserManager
    : STRUCT:
        - - users:
              - SEQ:
                  TYPENAME:
                    namespace:
                      NAMED: system
                    name: UnnamedUser
              - []
          - admins:
              - TUPLEARRAY:
                  CONTENT:
                    TYPENAME:
                      namespace:
                        NAMED: system
                      name: UnnamedUser
                  SIZE: 2
              - []
          - optional_user:
              - OPTION:
                  TYPENAME:
                    namespace:
                      NAMED: system
                    name: UnnamedUser
              - []
          - role_map:
              - MAP:
                  KEY: STR
                  VALUE:
                    TYPENAME:
                      namespace:
                        NAMED: system
                      name: UnnamedRole
              - []
          - nested_lists:
              - SEQ:
                  SEQ:
                    TYPENAME:
                      namespace:
                        NAMED: system
                      name: UnnamedUser
              - []
        - []
    ");
}

#[test]
#[allow(clippy::too_many_lines)]
fn enums_with_explicit_namespace() {
    // Test that enum variant types go to root namespace when no explicit namespace is given
    #[derive(Facet)]
    struct ErrorData {
        code: u32,
        message: String,
    }

    #[derive(Facet)]
    struct SuccessData {
        result: String,
    }

    #[derive(Facet)]
    struct ProcessingData {
        progress: f32,
        estimate: ErrorData,
    }

    // Enum with explicit namespace
    #[derive(Facet)]
    #[facet(fg::namespace = "api")]
    #[repr(C)]
    #[allow(unused)]
    enum Response {
        Success(SuccessData),
        Error(ErrorData),
        Processing {
            data: ProcessingData,
            extra: SuccessData,
        },
        Multipart(ErrorData, SuccessData),
        Empty,
    }

    let registry = reflect!(Response).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace:
        NAMED: api
      name: ErrorData
    : STRUCT:
        - - code:
              - U32
              - []
          - message:
              - STR
              - []
        - []
    ? namespace:
        NAMED: api
      name: ProcessingData
    : STRUCT:
        - - progress:
              - F32
              - []
          - estimate:
              - TYPENAME:
                  namespace:
                    NAMED: api
                  name: ErrorData
              - []
        - []
    ? namespace:
        NAMED: api
      name: Response
    : ENUM:
        - 0:
            Success:
              - NEWTYPE:
                  TYPENAME:
                    namespace:
                      NAMED: api
                    name: SuccessData
              - []
          1:
            Error:
              - NEWTYPE:
                  TYPENAME:
                    namespace:
                      NAMED: api
                    name: ErrorData
              - []
          2:
            Processing:
              - STRUCT:
                  - data:
                      - TYPENAME:
                          namespace:
                            NAMED: api
                          name: ProcessingData
                      - []
                  - extra:
                      - TYPENAME:
                          namespace:
                            NAMED: api
                          name: SuccessData
                      - []
              - []
          3:
            Multipart:
              - TUPLE:
                  - TYPENAME:
                      namespace:
                        NAMED: api
                      name: ErrorData
                  - TYPENAME:
                      namespace:
                        NAMED: api
                      name: SuccessData
              - []
          4:
            Empty:
              - UNIT
              - []
        - EXTERNAL
        - []
    ? namespace:
        NAMED: api
      name: SuccessData
    : STRUCT:
        - - result:
              - STR
              - []
        - []
    ");
}

#[test]
fn nested_structs_with_explicit_namespace() {
    // Test that deeply nested structs go to root namespace when no explicit namespace is given
    #[derive(Facet)]
    struct DeepInner {
        value: i32,
    }

    #[derive(Facet)]
    struct MiddleLayer {
        inner: DeepInner,
        inner_list: Vec<DeepInner>,
    }

    #[derive(Facet)]
    struct TopLayer {
        middle: MiddleLayer,
        direct_inner: DeepInner,
    }

    // Container with explicit namespace
    #[derive(Facet)]
    #[facet(fg::namespace = "nested")]
    struct Container {
        top: TopLayer,
        middle_direct: MiddleLayer,
        inner_direct: DeepInner,
    }

    let registry = reflect!(Container).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace:
        NAMED: nested
      name: Container
    : STRUCT:
        - - top:
              - TYPENAME:
                  namespace:
                    NAMED: nested
                  name: TopLayer
              - []
          - middle_direct:
              - TYPENAME:
                  namespace:
                    NAMED: nested
                  name: MiddleLayer
              - []
          - inner_direct:
              - TYPENAME:
                  namespace:
                    NAMED: nested
                  name: DeepInner
              - []
        - []
    ? namespace:
        NAMED: nested
      name: DeepInner
    : STRUCT:
        - - value:
              - I32
              - []
        - []
    ? namespace:
        NAMED: nested
      name: MiddleLayer
    : STRUCT:
        - - inner:
              - TYPENAME:
                  namespace:
                    NAMED: nested
                  name: DeepInner
              - []
          - inner_list:
              - SEQ:
                  TYPENAME:
                    namespace:
                      NAMED: nested
                    name: DeepInner
              - []
        - []
    ? namespace:
        NAMED: nested
      name: TopLayer
    : STRUCT:
        - - middle:
              - TYPENAME:
                  namespace:
                    NAMED: nested
                  name: MiddleLayer
              - []
          - direct_inner:
              - TYPENAME:
                  namespace:
                    NAMED: nested
                  name: DeepInner
              - []
        - []
    ");
}

#[test]
fn transparent_struct_chains() {
    // Test transparent struct chains - they should resolve to the final non-transparent type
    #[derive(Facet, Clone)]
    struct CoreId(String);

    #[derive(Facet, Clone)]
    #[facet(transparent)]
    struct WrapperId(CoreId);

    #[derive(Facet, Clone)]
    #[facet(transparent)]
    struct DoubleWrapperId(WrapperId);

    // Container with explicit namespace
    #[derive(Facet)]
    #[facet(fg::namespace = "identity")]
    struct NamespacedWrapper(DoubleWrapperId);

    #[derive(Facet)]
    struct IdContainer {
        id: NamespacedWrapper,
    }

    let registry = reflect!(IdContainer).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: IdContainer
    : STRUCT:
        - - id:
              - TYPENAME:
                  namespace:
                    NAMED: identity
                  name: NamespacedWrapper
              - []
        - []
    ? namespace:
        NAMED: identity
      name: CoreId
    : NEWTYPESTRUCT:
        - STR
        - []
    ? namespace:
        NAMED: identity
      name: NamespacedWrapper
    : NEWTYPESTRUCT:
        - TYPENAME:
            namespace:
              NAMED: identity
            name: CoreId
        - []
    ");
}

#[test]
fn mixed_containers_with_explicit_namespace() {
    // Test that various container types correctly reference root namespace types
    #[derive(Facet)]
    struct Item {
        id: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "storage")]
    struct MixedContainer {
        single: Item,
        vector: Vec<Item>,
        array: [Item; 3],
        option: Option<Item>,
        tuple: (Item, String),
        nested_option: Option<Vec<Item>>,
        complex_map: HashMap<String, Vec<Option<Item>>>,
    }

    let registry = reflect!(MixedContainer).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace:
        NAMED: storage
      name: Item
    : STRUCT:
        - - id:
              - STR
              - []
        - []
    ? namespace:
        NAMED: storage
      name: MixedContainer
    : STRUCT:
        - - single:
              - TYPENAME:
                  namespace:
                    NAMED: storage
                  name: Item
              - []
          - vector:
              - SEQ:
                  TYPENAME:
                    namespace:
                      NAMED: storage
                    name: Item
              - []
          - array:
              - TUPLEARRAY:
                  CONTENT:
                    TYPENAME:
                      namespace:
                        NAMED: storage
                      name: Item
                  SIZE: 3
              - []
          - option:
              - OPTION:
                  TYPENAME:
                    namespace:
                      NAMED: storage
                    name: Item
              - []
          - tuple:
              - TUPLE:
                  - TYPENAME:
                      namespace:
                        NAMED: storage
                      name: Item
                  - STR
              - []
          - nested_option:
              - OPTION:
                  SEQ:
                    TYPENAME:
                      namespace:
                        NAMED: storage
                      name: Item
              - []
          - complex_map:
              - MAP:
                  KEY: STR
                  VALUE:
                    SEQ:
                      OPTION:
                        TYPENAME:
                          namespace:
                            NAMED: storage
                          name: Item
              - []
        - []
    ");
}

#[test]
/// Same type appearing in **multiple inherited namespaces** including ROOT
fn no_namespace_pollution() {
    #[derive(Facet)]
    struct SharedType {
        value: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "alpha")]
    struct AlphaContainer {
        shared: SharedType,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "beta")]
    struct BetaContainer {
        shared: SharedType,
    }

    #[derive(Facet)]
    struct RootContainer {
        alpha: AlphaContainer,
        beta: BetaContainer,
        not_namespaced: SharedType,
    }

    let err = reflect!(RootContainer).unwrap_err();

    insta::assert_snapshot!(
        err,
        @r#"`facet_generate::reflection::namespace_tests::SharedType` generates as "SharedType" in two namespaces, "alpha" and "beta". A type can be in only one namespace. If the type has no namespace of its own, give it one with `#[facet(fg::namespace = "...")]`, or put it in ROOT with `#[facet(fg::namespace)]`. Or put the same `#[facet(fg::namespace = "...")]` on each field that holds it. For a type that you cannot annotate, call `RegistryBuilder::pin_type_in` before you add a type that reaches it. A pin must agree with the type's own `fg::namespace` and with each other pin of the type"#
    );
}

// Tests field-level namespace annotation: `#[facet(fg::namespace = "ns")] field: Type`
// This overrides the namespace for a specific field, placing the referenced type in that namespace.
#[test]
fn struct_field_points_to_type_in_a_namespace() {
    #[derive(Facet)]
    struct Child {
        value: String,
    }

    #[derive(Facet)]
    struct Parent {
        #[facet(fg::namespace = "other_namespace")]
        value: Child,
    }

    let registry = reflect!(Parent).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Parent
    : STRUCT:
        - - value:
              - TYPENAME:
                  namespace:
                    NAMED: other_namespace
                  name: Child
              - []
        - []
    ? namespace:
        NAMED: other_namespace
      name: Child
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ");
}

#[test]
fn enum_variant_field_points_to_type_in_a_namespace() {
    #[derive(Facet)]
    struct Child {
        value: String,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Parent {
        Value(#[facet(fg::namespace = "other_namespace")] Child),
    }

    let registry = reflect!(Parent).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Parent
    : ENUM:
        - 0:
            Value:
              - NEWTYPE:
                  TYPENAME:
                    namespace:
                      NAMED: other_namespace
                    name: Child
              - []
        - EXTERNAL
        - []
    ? namespace:
        NAMED: other_namespace
      name: Child
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ");
}

#[test]
fn enum_struct_variant_field_points_to_type_in_a_namespace() {
    #[derive(Facet)]
    struct Child {
        value: String,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Parent {
        Value {
            #[facet(fg::namespace = "other_namespace")]
            child: Child,
        },
    }

    let registry = reflect!(Parent).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Parent
    : ENUM:
        - 0:
            Value:
              - STRUCT:
                  - child:
                      - TYPENAME:
                          namespace:
                            NAMED: other_namespace
                          name: Child
                      - []
              - []
        - EXTERNAL
        - []
    ? namespace:
        NAMED: other_namespace
      name: Child
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ");
}

#[test]
fn enum_struct_variant_multiple_fields_with_different_namespaces() {
    #[derive(Facet)]
    struct TypeA {
        value: String,
    }

    #[derive(Facet)]
    struct TypeB {
        id: u32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Parent {
        Variant {
            #[facet(fg::namespace = "namespace_a")]
            field_a: TypeA,
            #[facet(fg::namespace = "namespace_b")]
            field_b: TypeB,
            regular_field: String,
        },
    }

    let registry = reflect!(Parent).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Parent
    : ENUM:
        - 0:
            Variant:
              - STRUCT:
                  - field_a:
                      - TYPENAME:
                          namespace:
                            NAMED: namespace_a
                          name: TypeA
                      - []
                  - field_b:
                      - TYPENAME:
                          namespace:
                            NAMED: namespace_b
                          name: TypeB
                      - []
                  - regular_field:
                      - STR
                      - []
              - []
        - EXTERNAL
        - []
    ? namespace:
        NAMED: namespace_a
      name: TypeA
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ? namespace:
        NAMED: namespace_b
      name: TypeB
    : STRUCT:
        - - id:
              - U32
              - []
        - []
    ");
}

// Tests that field-level namespace annotations propagate recursively to deeply nested types
#[test]
fn struct_field_recursively_points_to_type_in_a_namespace() {
    #[derive(Facet)]
    struct GrandChild {
        value: String,
    }

    #[derive(Facet)]
    struct Child {
        value: GrandChild,
    }

    #[derive(Facet)]
    struct Parent {
        #[facet(fg::namespace = "other_namespace")]
        value: Child,
    }

    let registry = reflect!(Parent).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Parent
    : STRUCT:
        - - value:
              - TYPENAME:
                  namespace:
                    NAMED: other_namespace
                  name: Child
              - []
        - []
    ? namespace:
        NAMED: other_namespace
      name: Child
    : STRUCT:
        - - value:
              - TYPENAME:
                  namespace:
                    NAMED: other_namespace
                  name: GrandChild
              - []
        - []
    ? namespace:
        NAMED: other_namespace
      name: GrandChild
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ");
}

#[test]
fn struct_field_with_pointer_inherits_namespace() {
    #[derive(Facet)]
    struct GrandChild {
        value: String,
    }

    #[derive(Facet)]
    struct Child {
        value: &'static GrandChild, // Pointer type that should inherit namespace
    }

    #[derive(Facet)]
    struct Parent {
        #[facet(fg::namespace = "other_namespace")]
        value: Child,
    }

    let registry = reflect!(Parent).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Parent
    : STRUCT:
        - - value:
              - TYPENAME:
                  namespace:
                    NAMED: other_namespace
                  name: Child
              - []
        - []
    ? namespace:
        NAMED: other_namespace
      name: Child
    : STRUCT:
        - - value:
              - TYPENAME:
                  namespace:
                    NAMED: other_namespace
                  name: GrandChild
              - []
        - []
    ? namespace:
        NAMED: other_namespace
      name: GrandChild
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ");
}

#[test]
fn struct_field_with_collection_inherits_namespace() {
    #[derive(Facet)]
    struct Item {
        id: u32,
    }

    #[derive(Facet)]
    struct Container {
        items: Vec<Item>, // Collection type that should inherit namespace
    }

    #[derive(Facet)]
    struct Parent {
        #[facet(fg::namespace = "collection_namespace")]
        container: Container,
    }

    let registry = reflect!(Parent).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Parent
    : STRUCT:
        - - container:
              - TYPENAME:
                  namespace:
                    NAMED: collection_namespace
                  name: Container
              - []
        - []
    ? namespace:
        NAMED: collection_namespace
      name: Container
    : STRUCT:
        - - items:
              - SEQ:
                  TYPENAME:
                    namespace:
                      NAMED: collection_namespace
                    name: Item
              - []
        - []
    ? namespace:
        NAMED: collection_namespace
      name: Item
    : STRUCT:
        - - id:
              - U32
              - []
        - []
    ");
}

#[test]
/// Same type appearing in ROOT and a named namespace
fn type_in_root_and_named_namespace() {
    #[derive(Facet)]
    struct Child {
        value: String,
    }

    mod other {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(fg::namespace = "other")]
        pub struct Child {
            value: i32,
        }
    }

    #[derive(Facet)]
    struct Parent {
        child: Child,
        other_child: other::Child,
    }

    let registry = reflect!(Parent).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Child
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ? namespace: ROOT
      name: Parent
    : STRUCT:
        - - child:
              - TYPENAME:
                  namespace: ROOT
                  name: Child
              - []
          - other_child:
              - TYPENAME:
                  namespace:
                    NAMED: other
                  name: Child
              - []
        - []
    ? namespace:
        NAMED: other
      name: Child
    : STRUCT:
        - - value:
              - I32
              - []
        - []
    ");
}

/// Same type appearing in ROOT (via type-level `#[facet(fg::namespace)]`) vs inherited namespace
#[test]
fn explicit_none_namespace() {
    #[derive(Facet)]
    struct SimpleType {
        value: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace)]
    struct ExplicitRootType {
        simple: SimpleType,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "wrapper")]
    struct WrapperType {
        explicit_root: ExplicitRootType,
        simple_direct: SimpleType,
    }

    let err = reflect!(WrapperType).unwrap_err();

    insta::assert_snapshot!(err, @r#"`facet_generate::reflection::namespace_tests::SimpleType` generates as "SimpleType" in two namespaces, "ROOT" and "wrapper". A type can be in only one namespace. If the type has no namespace of its own, give it one with `#[facet(fg::namespace = "...")]`, or put it in ROOT with `#[facet(fg::namespace)]`. Or put the same `#[facet(fg::namespace = "...")]` on each field that holds it. For a type that you cannot annotate, call `RegistryBuilder::pin_type_in` before you add a type that reaches it. A pin must agree with the type's own `fg::namespace` and with each other pin of the type"#);
}

// Tests the difference between `namespace = None` (clears context) and `namespace = "None"` (creates "None" namespace)
#[test]
fn namespace_named_none_as_string() {
    #[derive(Facet)]
    #[facet(fg::namespace = "None")]
    struct ExplicitNoneNamespace {
        value: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "wrapper")]
    struct Wrapper {
        none_named: ExplicitNoneNamespace,
    }

    let registry = reflect!(Wrapper).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace:
        NAMED: None
      name: ExplicitNoneNamespace
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ? namespace:
        NAMED: wrapper
      name: Wrapper
    : STRUCT:
        - - none_named:
              - TYPENAME:
                  namespace:
                    NAMED: None
                  name: ExplicitNoneNamespace
              - []
        - []
    ");
}

#[test]
/// Same type appearing in ROOT (via field-level `#[facet(fg::namespace)]`) vs inherited namespace
fn field_level_explicit_none_namespace() {
    #[derive(Facet)]
    struct SimpleType {
        value: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "container")]
    struct Container {
        #[facet(fg::namespace)]
        field: SimpleType,
        normal_field: SimpleType,
    }

    let err = reflect!(Container).unwrap_err();

    insta::assert_snapshot!(err, @r#"`facet_generate::reflection::namespace_tests::SimpleType` generates as "SimpleType" in two namespaces, "ROOT" and "container". A type can be in only one namespace. If the type has no namespace of its own, give it one with `#[facet(fg::namespace = "...")]`, or put it in ROOT with `#[facet(fg::namespace)]`. Or put the same `#[facet(fg::namespace = "...")]` on each field that holds it. For a type that you cannot annotate, call `RegistryBuilder::pin_type_in` before you add a type that reaches it. A pin must agree with the type's own `fg::namespace` and with each other pin of the type"#);
}

#[test]
fn enum_with_explicit_none_namespace() {
    #[derive(Facet)]
    #[facet(fg::namespace = "data")]
    struct DataType {
        value: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace)]
    #[repr(C)]
    #[allow(unused)]
    enum ExplicitRootEnum {
        Data(DataType),
        Empty,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "wrapper")]
    struct Wrapper {
        root_enum: ExplicitRootEnum,
        data_direct: DataType,
    }

    let registry = reflect!(Wrapper).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: ExplicitRootEnum
    : ENUM:
        - 0:
            Data:
              - NEWTYPE:
                  TYPENAME:
                    namespace:
                      NAMED: data
                    name: DataType
              - []
          1:
            Empty:
              - UNIT
              - []
        - EXTERNAL
        - []
    ? namespace:
        NAMED: data
      name: DataType
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ? namespace:
        NAMED: wrapper
      name: Wrapper
    : STRUCT:
        - - root_enum:
              - TYPENAME:
                  namespace: ROOT
                  name: ExplicitRootEnum
              - []
          - data_direct:
              - TYPENAME:
                  namespace:
                    NAMED: data
                  name: DataType
              - []
        - []
    ");
}

#[test]
fn deeply_nested_explicit_none() {
    #[derive(Facet)]
    #[facet(fg::namespace = "deep")]
    struct DeepType {
        value: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace)]
    struct MiddleType {
        deep: DeepType,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "outer")]
    struct OuterType {
        middle: MiddleType,
        deep_direct: DeepType,
    }

    let registry = reflect!(OuterType).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: MiddleType
    : STRUCT:
        - - deep:
              - TYPENAME:
                  namespace:
                    NAMED: deep
                  name: DeepType
              - []
        - []
    ? namespace:
        NAMED: deep
      name: DeepType
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ? namespace:
        NAMED: outer
      name: OuterType
    : STRUCT:
        - - middle:
              - TYPENAME:
                  namespace: ROOT
                  name: MiddleType
              - []
          - deep_direct:
              - TYPENAME:
                  namespace:
                    NAMED: deep
                  name: DeepType
              - []
        - []
    ");
}

#[test]
/// Same type appearing in multiple **inherited namespaces** from different parents
fn ambiguous_namespace_inheritance_should_error() {
    #[derive(Facet)]
    struct SharedType {
        value: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "namespace_a")]
    struct ParentA {
        shared: SharedType, // SharedType inherits "namespace_a"
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "namespace_b")]
    struct ParentB {
        shared: SharedType, // SharedType inherits "namespace_b" - conflict!
    }

    // This should cause an error because SharedType appears in both
    // "namespace_a" and "namespace_b" through different inheritance paths
    #[derive(Facet)]
    struct Root {
        parent_a: ParentA,
        parent_b: ParentB,
    }

    let err = reflect!(Root).unwrap_err();

    insta::assert_snapshot!(
        err,
        @r#"`facet_generate::reflection::namespace_tests::SharedType` generates as "SharedType" in two namespaces, "namespace_a" and "namespace_b". A type can be in only one namespace. If the type has no namespace of its own, give it one with `#[facet(fg::namespace = "...")]`, or put it in ROOT with `#[facet(fg::namespace)]`. Or put the same `#[facet(fg::namespace = "...")]` on each field that holds it. For a type that you cannot annotate, call `RegistryBuilder::pin_type_in` before you add a type that reaches it. A pin must agree with the type's own `fg::namespace` and with each other pin of the type"#
    );
}

#[test]
/// Two *different* types that share an identifier, one explicitly in `a` and one inherited into
/// `b`, are two types in two namespaces — not one type with an ambiguous namespace (#138).
fn different_types_with_same_name_in_different_namespaces_are_not_ambiguous() {
    mod one {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(fg::namespace = "a")]
        pub struct Child {
            pub x: u8,
        }
    }
    mod two {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Child {
            pub y: u8,
        }
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "b")]
    struct Parent {
        first: one::Child,
        second: two::Child, // inherits "b"
    }

    let registry = reflect!(Parent).unwrap();

    insta::assert_yaml_snapshot!(registry, @"
    ? namespace:
        NAMED: a
      name: Child
    : STRUCT:
        - - x:
              - U8
              - []
        - []
    ? namespace:
        NAMED: b
      name: Child
    : STRUCT:
        - - y:
              - U8
              - []
        - []
    ? namespace:
        NAMED: b
      name: Parent
    : STRUCT:
        - - first:
              - TYPENAME:
                  namespace:
                    NAMED: a
                  name: Child
              - []
          - second:
              - TYPENAME:
                  namespace:
                    NAMED: b
                  name: Child
              - []
        - []
    ");
}

#[test]
/// A transparent wrapper is the type it wraps, so reaching a type both directly and through a
/// wrapper under two inherited namespaces is still ambiguous.
fn ambiguous_namespace_inheritance_through_transparent_wrapper_should_error() {
    #[derive(Facet)]
    struct SharedType {
        value: String,
    }

    #[derive(Facet)]
    #[facet(transparent)]
    struct Wrapper(SharedType);

    #[derive(Facet)]
    #[facet(fg::namespace = "namespace_a")]
    struct ParentA {
        shared: SharedType,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "namespace_b")]
    struct ParentB {
        shared: Wrapper,
    }

    #[derive(Facet)]
    struct Root {
        parent_a: ParentA,
        parent_b: ParentB,
    }

    let err = reflect!(Root).unwrap_err();

    insta::assert_snapshot!(
        err,
        @r#"`facet_generate::reflection::namespace_tests::SharedType` generates as "SharedType" in two namespaces, "namespace_a" and "namespace_b". A type can be in only one namespace. If the type has no namespace of its own, give it one with `#[facet(fg::namespace = "...")]`, or put it in ROOT with `#[facet(fg::namespace)]`. Or put the same `#[facet(fg::namespace = "...")]` on each field that holds it. For a type that you cannot annotate, call `RegistryBuilder::pin_type_in` before you add a type that reaches it. A pin must agree with the type's own `fg::namespace` and with each other pin of the type"#
    );
}

#[test]
fn duplicate_names_in_same_explicit_namespace_error() {
    mod one {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(fg::namespace = "ns")]
        pub struct Delete {
            pub key: String,
        }
    }
    mod two {
        use crate as fg;
        use facet::Facet;

        #[derive(Facet)]
        #[facet(fg::namespace = "ns")]
        pub struct Delete {
            pub id: u32,
        }
    }

    #[derive(Facet)]
    struct Parent {
        a: one::Delete,
        b: two::Delete,
    }

    let err = reflect!(Parent).unwrap_err();

    insta::assert_snapshot!(err, @r#"two types generate as "Delete" in namespace "ns": `facet_generate::reflection::namespace_tests::one::Delete` and `facet_generate::reflection::namespace_tests::two::Delete`. Rename one with `#[facet(rename = "...")]` or give it its own namespace with `#[facet(fg::namespace = "...")]`"#);
}

#[test]
fn field_namespace_override_with_different_type_of_same_name_error() {
    mod one {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Delete {
            pub key: String,
        }
    }
    mod two {
        use facet::Facet;

        #[derive(Facet)]
        pub struct Delete {
            pub id: u32,
        }
    }

    #[derive(Facet)]
    struct ContainerA {
        #[facet(fg::namespace = "ns")]
        a: one::Delete,
    }

    #[derive(Facet)]
    struct ContainerB {
        #[facet(fg::namespace = "ns")]
        b: two::Delete,
    }

    let err = reflect!(ContainerA, ContainerB).unwrap_err();

    insta::assert_snapshot!(err, @r#"two types generate as "Delete" in namespace "ns": `facet_generate::reflection::namespace_tests::one::Delete` and `facet_generate::reflection::namespace_tests::two::Delete`. Rename one with `#[facet(rename = "...")]` or give it its own namespace with `#[facet(fg::namespace = "...")]`"#);
}

#[test]
fn explicit_namespace_prevents_inheritance_ambiguity() {
    // This test shows that explicit namespace annotations prevent inheritance conflicts

    #[derive(Facet)]
    #[facet(fg::namespace = "explicit")]
    struct SharedType {
        value: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "namespace_a")]
    struct ParentA {
        shared: SharedType, // SharedType has explicit "explicit" namespace
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "namespace_b")]
    struct ParentB {
        shared: SharedType, // SharedType still has explicit "explicit" namespace - no conflict
    }

    #[derive(Facet)]
    struct Root {
        parent_a: ParentA,
        parent_b: ParentB,
    }

    let registry = reflect!(Root).unwrap();

    // SharedType should only appear once in the "explicit" namespace
    let shared_type_entries: Vec<_> = registry.keys().filter(|k| k.name == "SharedType").collect();

    assert_eq!(shared_type_entries.len(), 1);
    assert_eq!(
        shared_type_entries[0].namespace,
        Namespace::Named("explicit".to_string())
    );
}

#[test]
fn fixed_namespace_pollution_with_explicit_annotations() {
    // Test showing how to fix namespace pollution by adding explicit namespace annotations
    #[derive(Facet)]
    #[facet(fg::namespace = "shared")]
    struct SharedType {
        value: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "alpha")]
    struct AlphaContainer {
        shared: SharedType, // SharedType has explicit "shared" namespace
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "beta")]
    struct BetaContainer {
        shared: SharedType, // SharedType still has explicit "shared" namespace - no conflict
    }

    #[derive(Facet)]
    struct RootContainer {
        alpha: AlphaContainer,
        beta: BetaContainer,
        not_namespaced: SharedType, // SharedType still has explicit "shared" namespace
    }

    let registry = reflect!(RootContainer).unwrap();

    // SharedType should only appear once in the "shared" namespace
    let shared_type_entries: Vec<_> = registry.keys().filter(|k| k.name == "SharedType").collect();

    assert_eq!(shared_type_entries.len(), 1);
    assert_eq!(
        shared_type_entries[0].namespace,
        Namespace::Named("shared".to_string())
    );

    // Verify the registry structure shows SharedType is only in the "shared" namespace
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: RootContainer
    : STRUCT:
        - - alpha:
              - TYPENAME:
                  namespace:
                    NAMED: alpha
                  name: AlphaContainer
              - []
          - beta:
              - TYPENAME:
                  namespace:
                    NAMED: beta
                  name: BetaContainer
              - []
          - not_namespaced:
              - TYPENAME:
                  namespace:
                    NAMED: shared
                  name: SharedType
              - []
        - []
    ? namespace:
        NAMED: alpha
      name: AlphaContainer
    : STRUCT:
        - - shared:
              - TYPENAME:
                  namespace:
                    NAMED: shared
                  name: SharedType
              - []
        - []
    ? namespace:
        NAMED: beta
      name: BetaContainer
    : STRUCT:
        - - shared:
              - TYPENAME:
                  namespace:
                    NAMED: shared
                  name: SharedType
              - []
        - []
    ? namespace:
        NAMED: shared
      name: SharedType
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ");
}

#[test]
fn mixed_field_and_type_level_explicit_override() {
    #[derive(Facet)]
    #[facet(fg::namespace = "parent")]
    struct Parent {
        #[facet(fg::namespace = "parent")]
        child: Child,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "child")]
    struct Child {
        value: String,
    }

    let registry = reflect!(Parent).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace:
        NAMED: child
      name: Child
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ? namespace:
        NAMED: parent
      name: Parent
    : STRUCT:
        - - child:
              - TYPENAME:
                  namespace:
                    NAMED: child
                  name: Child
              - []
        - []
    ");
}

#[test]
fn field_level_none_vs_type_level_named() {
    // Test that type-level explicit Named overrides field-level explicit None
    #[derive(Facet)]
    #[facet(fg::namespace = "type_wins")]
    struct Child {
        value: String,
    }

    #[derive(Facet)]
    struct Parent {
        #[facet(fg::namespace)] // Field-level explicit None
        child: Child, // But Child has type-level explicit "type_wins"
    }

    let registry = reflect!(Parent).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Parent
    : STRUCT:
        - - child:
              - TYPENAME:
                  namespace:
                    NAMED: type_wins
                  name: Child
              - []
        - []
    ? namespace:
        NAMED: type_wins
      name: Child
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ");
}

#[test]
fn field_level_named_vs_type_level_none() {
    // Test that type-level explicit None overrides field-level explicit Named
    #[derive(Facet)]
    #[facet(fg::namespace)]
    struct Child {
        value: String,
    }

    #[derive(Facet)]
    #[facet(fg::namespace = "parent")]
    struct Parent {
        #[facet(fg::namespace = "field_loses")] // Field-level explicit Named
        child: Child, // But Child has type-level explicit None
    }

    let registry = reflect!(Parent).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Child
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ? namespace:
        NAMED: parent
      name: Parent
    : STRUCT:
        - - child:
              - TYPENAME:
                  namespace: ROOT
                  name: Child
              - []
        - []
    ");
}

#[test]
fn same_type_with_different_field_level_overrides() {
    // Test that the same type appearing in different namespaces via different field-level overrides
    // correctly triggers ambiguity detection
    #[derive(Facet)]
    struct SharedType {
        value: String,
    }

    #[derive(Facet)]
    struct ContainerA {
        #[facet(fg::namespace = "namespace_a")]
        shared: SharedType,
    }

    #[derive(Facet)]
    struct ContainerB {
        #[facet(fg::namespace = "namespace_b")]
        shared: SharedType,
    }

    #[derive(Facet)]
    struct Root {
        a: ContainerA,
        b: ContainerB,
    }

    let err = reflect!(Root).unwrap_err();

    insta::assert_snapshot!(
        err,
        @r#"`facet_generate::reflection::namespace_tests::SharedType` generates as "SharedType" in two namespaces, "namespace_a" and "namespace_b". A type can be in only one namespace. If the type has no namespace of its own, give it one with `#[facet(fg::namespace = "...")]`, or put it in ROOT with `#[facet(fg::namespace)]`. Or put the same `#[facet(fg::namespace = "...")]` on each field that holds it. For a type that you cannot annotate, call `RegistryBuilder::pin_type_in` before you add a type that reaches it. A pin must agree with the type's own `fg::namespace` and with each other pin of the type"#
    );
}

#[test]
fn collection_inner_types_inherit_field_level_namespace() {
    // Test that inner types in collections properly inherit field-level namespace overrides
    #[derive(Facet)]
    struct Item {
        id: u32,
    }

    #[derive(Facet)]
    struct Container {
        #[facet(fg::namespace = "collection_ns")]
        items: Vec<Item>,
        #[facet(fg::namespace = "collection_ns")]
        item_map: HashMap<String, Item>,
    }

    let registry = reflect!(Container).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Container
    : STRUCT:
        - - items:
              - SEQ:
                  TYPENAME:
                    namespace:
                      NAMED: collection_ns
                    name: Item
              - []
          - item_map:
              - MAP:
                  KEY: STR
                  VALUE:
                    TYPENAME:
                      namespace:
                        NAMED: collection_ns
                      name: Item
              - []
        - []
    ? namespace:
        NAMED: collection_ns
      name: Item
    : STRUCT:
        - - id:
              - U32
              - []
        - []
    ");
}

#[test]
fn enum_tuple_variant_collection_inheritance() {
    // Test that collections in enum tuple variants inherit field-level namespace overrides
    #[derive(Facet)]
    struct Item1 {
        id: u32,
    }

    #[derive(Facet)]
    struct Item2 {
        id: u32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Container {
        Items(#[facet(fg::namespace = "ns1")] Vec<Item1>),
        ItemMap(#[facet(fg::namespace = "ns2")] HashMap<String, Item2>),
    }

    let registry = reflect!(Container).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Container
    : ENUM:
        - 0:
            Items:
              - NEWTYPE:
                  SEQ:
                    TYPENAME:
                      namespace:
                        NAMED: ns1
                      name: Item1
              - []
          1:
            ItemMap:
              - NEWTYPE:
                  MAP:
                    KEY: STR
                    VALUE:
                      TYPENAME:
                        namespace:
                          NAMED: ns2
                        name: Item2
              - []
        - EXTERNAL
        - []
    ? namespace:
        NAMED: ns1
      name: Item1
    : STRUCT:
        - - id:
              - U32
              - []
        - []
    ? namespace:
        NAMED: ns2
      name: Item2
    : STRUCT:
        - - id:
              - U32
              - []
        - []
    ");
}

#[test]
fn enum_struct_variant_collection_inheritance() {
    // Test that collections in enum struct variants inherit field-level namespace overrides
    #[derive(Facet)]
    struct Item1 {
        id: u32,
    }

    #[derive(Facet)]
    struct Item2 {
        id: u32,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Container {
        Data {
            #[facet(fg::namespace = "ns1")]
            items: Vec<Item1>,
            #[facet(fg::namespace = "ns2")]
            item_map: HashMap<String, Item2>,
        },
    }

    let registry = reflect!(Container).unwrap();
    insta::assert_yaml_snapshot!(registry, @"
    ? namespace: ROOT
      name: Container
    : ENUM:
        - 0:
            Data:
              - STRUCT:
                  - items:
                      - SEQ:
                          TYPENAME:
                            namespace:
                              NAMED: ns1
                            name: Item1
                      - []
                  - item_map:
                      - MAP:
                          KEY: STR
                          VALUE:
                            TYPENAME:
                              namespace:
                                NAMED: ns2
                              name: Item2
                      - []
              - []
        - EXTERNAL
        - []
    ? namespace:
        NAMED: ns1
      name: Item1
    : STRUCT:
        - - id:
              - U32
              - []
        - []
    ? namespace:
        NAMED: ns2
      name: Item2
    : STRUCT:
        - - id:
              - U32
              - []
        - []
    ");
}

// A field's own `fg::namespace` applies in every field position, and through an `Option`, an
// anonymous tuple and a transparent wrapper (#313). The referenced type goes in that namespace.

#[test]
fn tuple_variant_field_obeys_its_own_namespace() {
    #[derive(Facet)]
    struct Child {
        value: String,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum Parent {
        Value(#[facet(fg::namespace = "other_namespace")] Child, u8),
    }

    insta::assert_yaml_snapshot!(reflect!(Parent).unwrap(), @"
    ? namespace: ROOT
      name: Parent
    : ENUM:
        - 0:
            Value:
              - TUPLE:
                  - TYPENAME:
                      namespace:
                        NAMED: other_namespace
                      name: Child
                  - U8
              - []
        - EXTERNAL
        - []
    ? namespace:
        NAMED: other_namespace
      name: Child
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ");
}

#[test]
fn tuple_struct_field_obeys_its_own_namespace() {
    #[derive(Facet)]
    struct Child {
        value: String,
    }

    #[derive(Facet)]
    struct Parent(#[facet(fg::namespace = "other_namespace")] Child, u8);

    insta::assert_yaml_snapshot!(reflect!(Parent).unwrap(), @"
    ? namespace: ROOT
      name: Parent
    : TUPLESTRUCT:
        - - TYPENAME:
              namespace:
                NAMED: other_namespace
              name: Child
          - U8
        - []
    ? namespace:
        NAMED: other_namespace
      name: Child
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ");
}

#[test]
fn newtype_struct_field_obeys_its_own_namespace() {
    #[derive(Facet)]
    struct Child {
        value: String,
    }

    #[derive(Facet)]
    struct Parent(#[facet(fg::namespace = "other_namespace")] Child);

    insta::assert_yaml_snapshot!(reflect!(Parent).unwrap(), @"
    ? namespace: ROOT
      name: Parent
    : NEWTYPESTRUCT:
        - TYPENAME:
            namespace:
              NAMED: other_namespace
            name: Child
        - []
    ? namespace:
        NAMED: other_namespace
      name: Child
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ");
}

#[test]
fn struct_field_of_a_wrapping_type_obeys_its_own_namespace() {
    #[derive(Facet)]
    struct Child {
        value: String,
    }

    #[derive(Facet)]
    #[facet(transparent)]
    struct Wrapper(Child);

    #[derive(Facet)]
    struct Parent {
        #[facet(fg::namespace = "other_namespace")]
        optional: Option<Child>,
        #[facet(fg::namespace = "other_namespace")]
        tuple: (Child, u8),
        #[facet(fg::namespace = "other_namespace")]
        wrapped: Wrapper,
    }

    insta::assert_yaml_snapshot!(reflect!(Parent).unwrap(), @"
    ? namespace: ROOT
      name: Parent
    : STRUCT:
        - - optional:
              - OPTION:
                  TYPENAME:
                    namespace:
                      NAMED: other_namespace
                    name: Child
              - []
          - tuple:
              - TUPLE:
                  - TYPENAME:
                      namespace:
                        NAMED: other_namespace
                      name: Child
                  - U8
              - []
          - wrapped:
              - TYPENAME:
                  namespace:
                    NAMED: other_namespace
                  name: Child
              - []
        - []
    ? namespace:
        NAMED: other_namespace
      name: Child
    : STRUCT:
        - - value:
              - STR
              - []
        - []
    ");
}

// `fg::namespace` on a variant is an error, whatever the kind of the variant (#313).
#[test]
fn variant_namespace_is_an_error() {
    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum UnitVariant {
        #[facet(fg::namespace = "other_namespace")]
        Value,
    }

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum StructVariant {
        Kept(u8),
        #[facet(fg::namespace)]
        Value {
            value: String,
        },
    }

    assert_eq!(
        RegistryBuilder::new()
            .add_type::<UnitVariant>()
            .unwrap_err(),
        Error::NamespaceOnVariant {
            enum_name: "UnitVariant".to_string(),
            variant: "Value".to_string(),
        }
    );
    assert_eq!(
        RegistryBuilder::new()
            .add_type::<StructVariant>()
            .unwrap_err(),
        Error::NamespaceOnVariant {
            enum_name: "StructVariant".to_string(),
            variant: "Value".to_string(),
        }
    );
}

// Reflection reads a field's own `fg::namespace` in every field position, so a value that is not
// an identifier is an error in each of them.
#[test]
fn field_namespace_is_parsed_in_every_position() {
    #[derive(Facet)]
    struct Child {
        value: String,
    }

    #[derive(Facet)]
    #[facet(transparent)]
    struct Wrapper(Child);

    #[derive(Facet)]
    struct TupleStruct(#[facet(fg::namespace = "not an identifier")] Child, u8);

    #[derive(Facet)]
    struct NewTypeStruct(#[facet(fg::namespace = "not an identifier")] Child);

    #[derive(Facet)]
    #[repr(C)]
    #[allow(unused)]
    enum TupleVariant {
        Value(#[facet(fg::namespace = "not an identifier")] Child, u8),
    }

    #[derive(Facet)]
    struct Optional {
        #[facet(fg::namespace = "not an identifier")]
        optional: Option<Child>,
    }

    #[derive(Facet)]
    struct Tuple {
        #[facet(fg::namespace = "not an identifier")]
        tuple: (Child, u8),
    }

    #[derive(Facet)]
    struct Wrapped {
        #[facet(fg::namespace = "not an identifier")]
        wrapped: Wrapper,
    }

    #[derive(Facet)]
    struct NamedField {
        #[facet(fg::namespace = "not an identifier")]
        child: Child,
    }

    for (error, field) in [
        (reflect!(TupleStruct).unwrap_err(), "TupleStruct.0"),
        (reflect!(NewTypeStruct).unwrap_err(), "NewTypeStruct.0"),
        (reflect!(TupleVariant).unwrap_err(), "TupleVariant::Value.0"),
        (reflect!(Optional).unwrap_err(), "Optional.optional"),
        (reflect!(Tuple).unwrap_err(), "Tuple.tuple"),
        (reflect!(Wrapped).unwrap_err(), "Wrapped.wrapped"),
        (reflect!(NamedField).unwrap_err(), "NamedField.child"),
    ] {
        assert_eq!(
            error,
            crate::Error::InvalidNamespaceIdentifier {
                type_name: field.to_string(),
                value: "not an identifier".to_string(),
            }
        );
    }
}

// One home for each type (#306). Each type is registered in one namespace only. The namespace
// does not depend on the order of `add_type`, and a type that is reached in two namespaces is an
// error.
mod one_home {
    use std::collections::HashMap;

    use facet::Facet;

    use crate as fg;
    use crate::{
        Registry,
        error::Error,
        reflection::{
            RegistryBuilder,
            format::{ContainerFormat, Format, Namespace, QualifiedTypeName},
        },
    };

    /// The registry of `T` and then `U`, added in that order.
    fn add_two<'a, T: Facet<'a>, U: Facet<'a>>() -> Result<Registry, Error> {
        RegistryBuilder::new()
            .add_type::<T>()?
            .add_type::<U>()?
            .build()
    }

    /// The registry keys, as `namespace::name`.
    fn keys(registry: &Registry) -> Vec<String> {
        registry.keys().map(ToString::to_string).collect()
    }

    /// The case of #306: a renamed type that a namespaced type holds. Each order of `add_type`
    /// gives the same error.
    #[test]
    fn a_renamed_type_reached_from_root_and_a_namespace_is_an_error_in_either_order() {
        #[derive(Facet)]
        #[facet(rename = "Kid")]
        struct Child {
            a: u8,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "api")]
        struct Holder {
            c: Child,
        }

        let child_first = add_two::<Child, Holder>().unwrap_err();
        let holder_first = add_two::<Holder, Child>().unwrap_err();
        assert_eq!(child_first, holder_first);
        assert_eq!(
            child_first,
            Error::TwoNamespaces {
                type_name: "Kid".to_string(),
                rust_path: "facet_generate::reflection::namespace_tests::one_home::Child"
                    .to_string(),
                first: "ROOT".to_string(),
                second: "api".to_string(),
            }
        );
        insta::assert_snapshot!(child_first, @r#"`facet_generate::reflection::namespace_tests::one_home::Child` generates as "Kid" in two namespaces, "ROOT" and "api". A type can be in only one namespace. If the type has no namespace of its own, give it one with `#[facet(fg::namespace = "...")]`, or put it in ROOT with `#[facet(fg::namespace)]`. Or put the same `#[facet(fg::namespace = "...")]` on each field that holds it. For a type that you cannot annotate, call `RegistryBuilder::pin_type_in` before you add a type that reaches it. A pin must agree with the type's own `fg::namespace` and with each other pin of the type"#);
    }

    /// An unannotated type that is reached from ROOT and from a namespace is an error, in each
    /// order of `add_type` and in one walk.
    #[test]
    fn an_unannotated_type_reached_from_root_and_a_namespace_is_an_error_in_either_order() {
        #[derive(Facet)]
        struct Child {
            a: u8,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "api")]
        struct ApiHolder {
            c: Child,
        }

        #[derive(Facet)]
        struct RootHolder {
            c: Child,
        }

        #[derive(Facet)]
        struct Both {
            api: ApiHolder,
            root: RootHolder,
        }

        let root_first = add_two::<RootHolder, ApiHolder>().unwrap_err();
        let api_first = add_two::<ApiHolder, RootHolder>().unwrap_err();
        assert_eq!(root_first, api_first);

        let one_walk = RegistryBuilder::new().add_type::<Both>().unwrap_err();
        assert_eq!(one_walk, root_first);
    }

    /// One instance of a generic type that is reached from two namespaces is an error, and each
    /// order of `add_type` gives the same error.
    #[test]
    fn a_generic_instance_reached_from_two_namespaces_is_an_error_in_either_order() {
        #[derive(Facet)]
        struct Generic<T> {
            value: T,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "a")]
        struct HolderA {
            g: Generic<u8>,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "b")]
        struct HolderB {
            g: Generic<u8>,
        }

        let a_first = add_two::<HolderA, HolderB>().unwrap_err();
        let b_first = add_two::<HolderB, HolderA>().unwrap_err();
        assert_eq!(a_first, b_first);
    }

    /// A transparent wrapper with its own namespace puts the type it wraps in that namespace. A
    /// direct reach of the same type from ROOT is an error, in each order.
    #[test]
    fn a_wrapper_namespace_and_a_direct_reach_from_root_are_an_error_in_either_order() {
        #[derive(Facet)]
        struct Leaf {
            id: u32,
        }

        #[derive(Facet)]
        #[facet(transparent, fg::namespace = "wrappers")]
        struct Wrapper(Leaf);

        #[derive(Facet)]
        struct Wrapped {
            w: Wrapper,
        }

        #[derive(Facet)]
        struct Direct {
            l: Leaf,
        }

        let wrapped_first = add_two::<Wrapped, Direct>().unwrap_err();
        let direct_first = add_two::<Direct, Wrapped>().unwrap_err();
        assert_eq!(wrapped_first, direct_first);
    }

    /// After `add_type`, `format_of` names a type in the namespace that it inherits, with its
    /// rename applied.
    #[test]
    fn format_of_gives_the_inherited_namespace_after_add_type() {
        #[derive(Facet)]
        struct Plain {
            a: u8,
        }

        #[derive(Facet)]
        #[facet(rename = "Kid")]
        struct Child {
            a: u8,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "api")]
        struct Holder {
            plain: Plain,
            child: Child,
        }

        let builder = RegistryBuilder::new().add_type::<Holder>().unwrap();
        assert_eq!(
            builder.format_of::<Plain>().unwrap(),
            Format::TypeName(QualifiedTypeName::namespaced(
                "api".to_string(),
                "Plain".to_string()
            ))
        );
        assert_eq!(
            builder.format_of::<Child>().unwrap(),
            Format::TypeName(QualifiedTypeName::namespaced(
                "api".to_string(),
                "Kid".to_string()
            ))
        );
    }

    /// A recursive type and two mutually recursive types in an inherited namespace are each
    /// registered once, in that namespace.
    #[test]
    fn recursion_in_an_inherited_namespace_registers_each_type_once() {
        #[derive(Facet)]
        #[allow(
            clippy::use_self,
            reason = "A fixture names its own type, as user code does."
        )]
        struct Node {
            next: Option<Box<Node>>,
        }

        #[derive(Facet)]
        struct Ping {
            pong: Option<Box<Pong>>,
        }

        #[derive(Facet)]
        struct Pong {
            pings: Vec<Ping>,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "api")]
        struct Holder {
            node: Node,
            ping: Ping,
        }

        let registry = add_two::<Holder, Holder>().unwrap();
        assert_eq!(
            keys(&registry),
            ["api::Holder", "api::Node", "api::Ping", "api::Pong"]
        );
    }

    /// A type that two holders reach in the same namespace, one through its own namespace and one
    /// through a field namespace, is registered once.
    #[test]
    fn a_type_reached_twice_in_one_namespace_is_registered_once() {
        #[derive(Facet)]
        struct Child {
            a: u8,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "api")]
        struct ApiHolder {
            c: Child,
        }

        #[derive(Facet)]
        struct RootHolder {
            #[facet(fg::namespace = "api")]
            c: Child,
        }

        for registry in [
            add_two::<ApiHolder, RootHolder>().unwrap(),
            add_two::<RootHolder, ApiHolder>().unwrap(),
        ] {
            assert_eq!(
                keys(&registry),
                ["ROOT::RootHolder", "api::ApiHolder", "api::Child"]
            );
        }
    }

    /// A `type_tag` names a type in ROOT, and ignores the type's own namespace. The fields of the
    /// type still take that namespace.
    #[test]
    fn a_type_tag_ignores_the_types_own_namespace() {
        #[derive(Facet)]
        struct Child {
            a: u8,
        }

        #[derive(Facet)]
        #[facet(type_tag = "Tagged", fg::namespace = "own")]
        struct Original {
            child: Child,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "api")]
        struct Holder {
            tagged: Original,
        }

        let registry = add_two::<Holder, Original>().unwrap();
        insta::assert_yaml_snapshot!(registry, @"
        ? namespace: ROOT
          name: Tagged
        : STRUCT:
            - - child:
                  - TYPENAME:
                      namespace:
                        NAMED: own
                      name: Child
                  - []
            - []
        ? namespace:
            NAMED: api
          name: Holder
        : STRUCT:
            - - tagged:
                  - TYPENAME:
                      namespace: ROOT
                      name: Tagged
                  - []
            - []
        ? namespace:
            NAMED: own
          name: Child
        : STRUCT:
            - - a:
                  - U8
                  - []
            - []
        ");
    }

    /// `add_type_in` adds an unannotated type in the namespace that it is given, with the
    /// unannotated types that it reaches.
    #[test]
    fn add_type_in_puts_an_unannotated_type_in_the_namespace() {
        #[derive(Facet)]
        struct Child {
            a: u8,
        }

        #[derive(Facet)]
        struct Parent {
            c: Child,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "own")]
        struct Annotated {
            c: Child,
        }

        let registry = RegistryBuilder::new()
            .add_type_in::<Parent>("api")
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(keys(&registry), ["api::Child", "api::Parent"]);

        // A type with its own namespace keeps it, and its fields take that namespace.
        let registry = RegistryBuilder::new()
            .add_type_in::<Annotated>("api")
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(keys(&registry), ["own::Annotated", "own::Child"]);

        // ROOT is the namespace of `add_type`.
        let registry = RegistryBuilder::new()
            .add_type_in::<Parent>(Namespace::Root)
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(keys(&registry), ["ROOT::Child", "ROOT::Parent"]);
    }

    /// `add_type_in` takes a `&str`, a `String` or a `Namespace`. A string gives a named
    /// namespace.
    #[test]
    fn add_type_in_takes_a_str_a_string_or_a_namespace() {
        #[derive(Facet)]
        struct Child {
            a: u8,
        }

        #[derive(Facet)]
        struct Parent {
            c: Child,
        }

        let registry = RegistryBuilder::new()
            .add_type_in::<Parent>("api")
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(keys(&registry), ["api::Child", "api::Parent"]);

        let registry = RegistryBuilder::new()
            .add_type_in::<Parent>("api".to_string())
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(keys(&registry), ["api::Child", "api::Parent"]);

        let registry = RegistryBuilder::new()
            .add_type_in::<Parent>(Namespace::Root)
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(keys(&registry), ["ROOT::Child", "ROOT::Parent"]);
    }

    /// `add_type_in` uses the same rule for a namespace name as `fg::namespace`. A name that
    /// is not a valid identifier is an error, and an empty name is an error too.
    #[test]
    fn add_type_in_with_an_invalid_namespace_name_is_an_error() {
        #[derive(Facet)]
        struct Child {
            a: u8,
        }

        for name in ["my-api", "1api", "api.v1", ""] {
            let err = RegistryBuilder::new()
                .add_type_in::<Child>(name)
                .unwrap_err();
            assert_eq!(
                err,
                Error::InvalidNamespaceIdentifier {
                    type_name: "Child".to_string(),
                    value: name.to_string(),
                },
                "{name:?}"
            );
        }

        let err = RegistryBuilder::new()
            .add_type_in::<Child>(Namespace::Named(String::new()))
            .unwrap_err();
        assert_eq!(
            err,
            Error::InvalidNamespaceIdentifier {
                type_name: "Child".to_string(),
                value: String::new(),
            }
        );
        assert_eq!(
            err.to_string(),
            r#"the namespace "" of `Child` is not a valid identifier. A namespace starts with a letter or `_`, and has only letters, digits and `_` after that"#
        );
    }

    /// A type added with `add_type_in` in one namespace and reached from another namespace is an
    /// error, in each order.
    #[test]
    fn add_type_in_and_a_reach_from_another_namespace_is_an_error_in_either_order() {
        #[derive(Facet)]
        struct Child {
            a: u8,
        }

        #[derive(Facet)]
        struct RootHolder {
            c: Child,
        }

        let in_first = RegistryBuilder::new()
            .add_type_in::<Child>("api")
            .unwrap()
            .add_type::<RootHolder>()
            .unwrap_err();
        let in_last = RegistryBuilder::new()
            .add_type::<RootHolder>()
            .unwrap()
            .add_type_in::<Child>("api")
            .unwrap_err();
        assert_eq!(in_first, in_last);
        assert!(
            matches!(in_first, Error::TwoNamespaces { .. }),
            "{in_first:?}"
        );
    }

    /// The shape of the types that Crux registers for an effect in a namespace. Crux adds each
    /// operation and its output with `add_type_in` in the namespace of the effect, before the
    /// effect enum. The enum reaches the same types in its namespace, so each type has one home.
    #[test]
    fn an_operation_added_in_the_namespace_of_its_effect_has_one_home() {
        #[derive(Facet)]
        struct RenderOperation;

        #[derive(Facet)]
        struct Output {
            done: bool,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "Feature")]
        #[repr(C)]
        #[allow(unused)]
        enum EffectFfi {
            Render(RenderOperation),
            Output(Output),
        }

        let registry = RegistryBuilder::new()
            .add_type_in::<RenderOperation>("Feature")
            .unwrap()
            .add_type_in::<Output>("Feature")
            .unwrap()
            .add_type::<EffectFfi>()
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(
            keys(&registry),
            [
                "Feature::EffectFfi",
                "Feature::Output",
                "Feature::RenderOperation"
            ]
        );

        // With `add_type`, the operation is in ROOT, and the effect reaches it in `Feature`.
        let err = RegistryBuilder::new()
            .add_type::<RenderOperation>()
            .unwrap()
            .add_type::<EffectFfi>()
            .unwrap_err();
        assert!(matches!(err, Error::TwoNamespaces { .. }), "{err:?}");
    }

    /// Before `add_type`, `format_of` names an unannotated type in ROOT. After `add_type_in`,
    /// it names the type in its home.
    #[test]
    fn format_of_an_unannotated_type_is_root_until_it_is_added() {
        #[derive(Facet)]
        struct Child {
            a: u8,
        }

        let root = Format::TypeName(QualifiedTypeName::root("Child".to_string()));
        let api = Format::TypeName(QualifiedTypeName::namespaced(
            "api".to_string(),
            "Child".to_string(),
        ));
        let builder = RegistryBuilder::new();
        assert_eq!(builder.format_of::<Child>().unwrap(), root);
        let builder = builder.add_type_in::<Child>("api").unwrap();
        assert_eq!(builder.format_of::<Child>().unwrap(), api);
    }

    /// `#[facet(fg::namespace)]` on a field of a type in a named namespace puts an unannotated
    /// type in ROOT. A type in ROOT that holds the same type agrees with it.
    #[test]
    fn a_field_root_pin_in_a_named_namespace_puts_the_type_in_root() {
        #[derive(Facet)]
        struct Child {
            a: u8,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "api")]
        struct ApiHolder {
            #[facet(fg::namespace)]
            c: Child,
        }

        #[derive(Facet)]
        struct RootHolder {
            c: Child,
        }

        for registry in [
            add_two::<ApiHolder, RootHolder>().unwrap(),
            add_two::<RootHolder, ApiHolder>().unwrap(),
        ] {
            assert_eq!(
                keys(&registry),
                ["ROOT::Child", "ROOT::RootHolder", "api::ApiHolder"]
            );
        }
    }

    /// The case of Crux: a pin puts an unannotated type in a namespace, also when an unannotated
    /// field of a type in ROOT holds it. The types that the pinned type reaches follow it. The
    /// order of `add_type` after the pin has no effect.
    #[test]
    fn a_pin_wins_over_a_reach_from_an_unannotated_field_in_root_in_either_order() {
        #[derive(Facet)]
        struct Child {
            a: u8,
        }

        #[derive(Facet)]
        struct Account {
            child: Child,
        }

        #[derive(Facet)]
        struct Model {
            account: Account,
        }

        let model_first = RegistryBuilder::new()
            .pin_type_in::<Account>("account")
            .unwrap()
            .add_type::<Model>()
            .unwrap()
            .add_type_in::<Account>("account")
            .unwrap()
            .build()
            .unwrap();
        let account_first = RegistryBuilder::new()
            .pin_type_in::<Account>("account")
            .unwrap()
            .add_type_in::<Account>("account")
            .unwrap()
            .add_type::<Model>()
            .unwrap()
            .build()
            .unwrap();
        // `add_type` reaches the pinned type from ROOT, and the pin still wins.
        let add_type = RegistryBuilder::new()
            .pin_type_in::<Account>("account")
            .unwrap()
            .add_type::<Account>()
            .unwrap()
            .add_type::<Model>()
            .unwrap()
            .build()
            .unwrap();
        for registry in [&model_first, &account_first, &add_type] {
            assert_eq!(
                keys(registry),
                ["ROOT::Model", "account::Account", "account::Child"]
            );
        }
        let Some(ContainerFormat::Struct(fields, _)) =
            model_first.get(&QualifiedTypeName::root("Model".to_string()))
        else {
            panic!("Model is not a struct");
        };
        assert_eq!(
            fields[0].value,
            Format::TypeName(QualifiedTypeName::namespaced(
                "account".to_string(),
                "Account".to_string()
            ))
        );
    }

    /// A pin wins over the `fg::namespace` of a field that holds the type, as the type's own
    /// namespace does.
    #[test]
    fn a_pin_wins_over_a_field_namespace() {
        #[derive(Facet)]
        struct Account {
            a: u8,
        }

        #[derive(Facet)]
        struct Holder {
            #[facet(fg::namespace = "other")]
            account: Account,
        }

        let registry = RegistryBuilder::new()
            .pin_type_in::<Account>("account")
            .unwrap()
            .add_type::<Holder>()
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(keys(&registry), ["ROOT::Holder", "account::Account"]);
    }

    /// A pin wins over the `fg::namespace` of a transparent wrapper that holds the type. A pin on
    /// a transparent wrapper with no `fg::namespace` pins the type that it wraps.
    #[test]
    fn a_pin_applies_to_the_type_that_a_transparent_wrapper_wraps() {
        #[derive(Facet)]
        struct Leaf {
            id: u32,
        }

        #[derive(Facet)]
        #[facet(transparent, fg::namespace = "wrappers")]
        struct Wrapper(Leaf);

        #[derive(Facet)]
        #[facet(transparent)]
        struct Plain(Leaf);

        #[derive(Facet)]
        struct Holder {
            w: Wrapper,
            p: Plain,
            l: Leaf,
        }

        let pinned_leaf = RegistryBuilder::new()
            .pin_type_in::<Leaf>("leaves")
            .unwrap()
            .add_type::<Holder>()
            .unwrap()
            .build()
            .unwrap();
        let pinned_plain = RegistryBuilder::new()
            .pin_type_in::<Plain>("leaves")
            .unwrap()
            .add_type::<Holder>()
            .unwrap()
            .build()
            .unwrap();
        for registry in [&pinned_leaf, &pinned_plain] {
            assert_eq!(keys(registry), ["ROOT::Holder", "leaves::Leaf"]);
        }
    }

    /// The `fg::namespace` of a transparent wrapper counts as the own namespace of the wrapper.
    /// A pin on the wrapper to the same namespace is accepted and records nothing. A pin to a
    /// different namespace is an error.
    #[test]
    fn a_pin_on_a_wrapper_with_its_own_namespace_must_agree_with_it() {
        #[derive(Facet)]
        struct Leaf {
            id: u32,
        }

        #[derive(Facet)]
        #[facet(transparent, fg::namespace = "wrappers")]
        struct Wrapper(Leaf);

        #[derive(Facet)]
        struct Holder {
            w: Wrapper,
        }

        let builder = RegistryBuilder::new()
            .pin_type_in::<Wrapper>("wrappers")
            .unwrap();
        assert!(builder.pins.is_empty());
        let registry = builder.add_type::<Holder>().unwrap().build().unwrap();
        assert_eq!(keys(&registry), ["ROOT::Holder", "wrappers::Leaf"]);

        let err = RegistryBuilder::new()
            .pin_type_in::<Wrapper>("leaves")
            .unwrap_err();
        assert_eq!(
            err,
            Error::TwoNamespaces {
                type_name: "Leaf".to_string(),
                rust_path: "facet_generate::reflection::namespace_tests::one_home::Leaf"
                    .to_string(),
                first: "leaves".to_string(),
                second: "wrappers".to_string(),
            }
        );
    }

    /// A pin on a transparent wrapper with no `fg::namespace` must agree with the own namespace
    /// of the type that it wraps.
    #[test]
    fn a_pin_on_a_plain_wrapper_must_agree_with_the_namespace_of_the_wrapped_type() {
        #[derive(Facet)]
        #[facet(fg::namespace = "own")]
        struct Leaf {
            id: u32,
        }

        #[derive(Facet)]
        #[facet(transparent)]
        struct Plain(Leaf);

        let builder = RegistryBuilder::new().pin_type_in::<Plain>("own").unwrap();
        assert!(builder.pins.is_empty());

        let err = RegistryBuilder::new()
            .pin_type_in::<Plain>("other")
            .unwrap_err();
        assert!(matches!(err, Error::TwoNamespaces { .. }), "{err:?}");
    }

    /// A pin on a type with its own `fg::namespace` is accepted if the namespaces agree, and
    /// records nothing. If they differ, the pin is an error. The result is the same in each order
    /// of the pin and `add_type`.
    #[test]
    fn a_pin_on_a_type_with_its_own_namespace_must_agree_in_either_order() {
        #[derive(Facet)]
        struct Child {
            a: u8,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "own")]
        struct Annotated {
            c: Child,
        }

        let builder = RegistryBuilder::new()
            .pin_type_in::<Annotated>("own")
            .unwrap();
        assert!(builder.pins.is_empty());
        let pin_first = builder.add_type::<Annotated>().unwrap().build().unwrap();
        let pin_last = RegistryBuilder::new()
            .add_type::<Annotated>()
            .unwrap()
            .pin_type_in::<Annotated>("own")
            .unwrap()
            .build()
            .unwrap();
        for registry in [&pin_first, &pin_last] {
            assert_eq!(keys(registry), ["own::Annotated", "own::Child"]);
        }

        let pin_first = RegistryBuilder::new()
            .pin_type_in::<Annotated>("pinned")
            .unwrap_err();
        let pin_last = RegistryBuilder::new()
            .add_type::<Annotated>()
            .unwrap()
            .pin_type_in::<Annotated>("pinned")
            .unwrap_err();
        assert_eq!(pin_first, pin_last);
        assert_eq!(
            pin_first,
            Error::TwoNamespaces {
                type_name: "Annotated".to_string(),
                rust_path: "facet_generate::reflection::namespace_tests::one_home::Annotated"
                    .to_string(),
                first: "own".to_string(),
                second: "pinned".to_string(),
            }
        );
    }

    /// The bare `#[facet(fg::namespace)]` puts a type in ROOT. A pin to ROOT agrees with it, and
    /// a pin to a named namespace is an error.
    #[test]
    fn a_pin_on_a_type_in_root_by_its_own_attribute_must_be_root() {
        #[derive(Facet)]
        #[facet(fg::namespace)]
        struct Rooted {
            a: u8,
        }

        let builder = RegistryBuilder::new()
            .pin_type_in::<Rooted>(Namespace::Root)
            .unwrap();
        assert!(builder.pins.is_empty());

        let err = RegistryBuilder::new()
            .pin_type_in::<Rooted>("api")
            .unwrap_err();
        assert_eq!(
            err,
            Error::TwoNamespaces {
                type_name: "Rooted".to_string(),
                rust_path: "facet_generate::reflection::namespace_tests::one_home::Rooted"
                    .to_string(),
                first: "ROOT".to_string(),
                second: "api".to_string(),
            }
        );
    }

    /// A pin goes through `Option`, collections, maps, tuples, pointers and transparent wrappers
    /// to each struct or enum that the type holds, at any depth. The fields of a pinned type
    /// follow it.
    #[test]
    fn a_pin_goes_through_structure_to_each_struct_or_enum_that_the_type_holds() {
        #[derive(Facet)]
        struct Child {
            a: u8,
        }

        #[derive(Facet)]
        struct A {
            c: Child,
        }

        #[derive(Facet, PartialEq, Eq, Hash)]
        struct B {
            b: u8,
        }

        #[derive(Facet)]
        #[facet(transparent)]
        struct List(Vec<A>);

        /// The registry keys after a pin of `S` in `p` and an `add_type` of `S`.
        fn pinned<'a, S: Facet<'a>>() -> Vec<String> {
            let registry = RegistryBuilder::new()
                .pin_type_in::<S>("p")
                .unwrap()
                .add_type::<S>()
                .unwrap()
                .build()
                .unwrap();
            keys(&registry)
        }

        let a = ["p::A", "p::Child"];
        let a_and_b = ["p::A", "p::B", "p::Child"];
        assert_eq!(pinned::<Option<A>>(), a);
        assert_eq!(pinned::<Vec<A>>(), a);
        assert_eq!(pinned::<Box<A>>(), a);
        assert_eq!(pinned::<[A; 2]>(), a);
        assert_eq!(pinned::<std::sync::Arc<A>>(), a);
        assert_eq!(pinned::<List>(), a);
        assert_eq!(pinned::<(A, B)>(), a_and_b);
        assert_eq!(pinned::<HashMap<B, A>>(), a_and_b);
        assert_eq!(pinned::<Vec<Option<(A, Box<B>)>>>(), a_and_b);
    }

    /// A pin of a type puts the same types in the namespace as `fg::namespace` on a field of
    /// that type does.
    #[test]
    fn a_pin_reaches_the_same_types_as_a_field_namespace() {
        #[derive(Facet)]
        struct Child {
            a: u8,
        }

        #[derive(Facet)]
        struct A {
            c: Child,
        }

        #[derive(Facet, PartialEq, Eq, Hash)]
        struct B {
            b: u8,
        }

        #[derive(Facet)]
        #[facet(transparent)]
        struct List(Vec<A>);

        #[derive(Facet)]
        struct WithField<S> {
            #[facet(fg::namespace = "p")]
            f: S,
        }

        #[derive(Facet)]
        struct Plain<S> {
            f: S,
        }

        /// The keys in `p`, with a pin of `S` and with `fg::namespace` on a field of type `S`.
        fn both<'a, S: Facet<'a>>() -> (Vec<String>, Vec<String>) {
            let in_p = |registry: Registry| {
                keys(&registry)
                    .into_iter()
                    .filter(|key| key.starts_with("p::"))
                    .collect::<Vec<_>>()
            };
            let pinned = RegistryBuilder::new()
                .pin_type_in::<S>("p")
                .unwrap()
                .add_type::<Plain<S>>()
                .unwrap()
                .build()
                .unwrap();
            let field = RegistryBuilder::new()
                .add_type::<WithField<S>>()
                .unwrap()
                .build()
                .unwrap();
            (in_p(pinned), in_p(field))
        }

        for (pinned, field) in [
            both::<A>(),
            both::<Option<A>>(),
            both::<Box<A>>(),
            both::<List>(),
            both::<HashMap<B, A>>(),
            both::<Vec<Option<(A, Box<B>)>>>(),
        ] {
            assert_ne!(pinned, Vec::<String>::new());
            assert_eq!(pinned, field);
        }
    }

    /// Each type that a pin reaches follows the rules for its own `fg::namespace`. A type whose
    /// namespace agrees with the pin is accepted and gets no pin. A type whose namespace differs
    /// is an error.
    #[test]
    fn each_type_that_a_pin_reaches_must_agree_with_its_own_namespace() {
        #[derive(Facet)]
        struct Plain {
            a: u8,
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "own")]
        struct Annotated {
            a: u8,
        }

        let builder = RegistryBuilder::new()
            .pin_type_in::<(Plain, Annotated)>("own")
            .unwrap();
        assert_eq!(builder.pins.len(), 1);
        let registry = builder
            .add_type::<(Plain, Annotated)>()
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(keys(&registry), ["own::Annotated", "own::Plain"]);

        let err = RegistryBuilder::new()
            .pin_type_in::<Vec<(Plain, Annotated)>>("p")
            .unwrap_err();
        assert_eq!(
            err,
            Error::TwoNamespaces {
                type_name: "Annotated".to_string(),
                rust_path: "facet_generate::reflection::namespace_tests::one_home::Annotated"
                    .to_string(),
                first: "own".to_string(),
                second: "p".to_string(),
            }
        );
    }

    /// `format_of` names the types that a pin reaches in the pinned namespace before any
    /// `add_type` reaches them.
    #[test]
    fn format_of_a_pinned_collection_names_the_type_that_it_holds_in_the_pin() {
        #[derive(Facet)]
        struct Item {
            a: u8,
        }

        let builder = RegistryBuilder::new()
            .pin_type_in::<Vec<Item>>("p")
            .unwrap();
        assert_eq!(
            builder.format_of::<Vec<Item>>().unwrap(),
            Format::Seq(Box::new(Format::TypeName(QualifiedTypeName::namespaced(
                "p".to_string(),
                "Item".to_string()
            ))))
        );
    }

    /// A pin on a type that doesn't hold a struct or an enum is an error.
    #[test]
    fn a_pin_on_a_type_that_holds_no_struct_or_enum_is_an_error() {
        #[derive(Facet)]
        #[facet(transparent)]
        struct Id(u32);

        #[derive(Facet)]
        #[facet(transparent)]
        struct Blob(#[facet(fg::bytes)] Vec<u8>);

        /// The `type_name` of the error for a pin on `T`.
        fn rejected<'a, T: Facet<'a>>() -> String {
            match RegistryBuilder::new().pin_type_in::<T>("api").unwrap_err() {
                Error::NothingToPin { type_name } => type_name,
                err => panic!("{err:?}"),
            }
        }

        assert_eq!(
            [
                rejected::<u32>(),
                rejected::<String>(),
                rejected::<Option<u32>>(),
                rejected::<Vec<u8>>(),
                rejected::<Box<String>>(),
                rejected::<(u8, bool)>(),
                rejected::<()>(),
                rejected::<std::marker::PhantomData<Id>>(),
                rejected::<Id>(),
                rejected::<Blob>(),
            ],
            [
                "u32",
                "String",
                "Option<u32>",
                "Vec<u8>",
                "Box<String>",
                "(u8, bool)",
                "()",
                "PhantomData",
                "Id",
                "Blob",
            ]
        );
        let err = RegistryBuilder::new()
            .pin_type_in::<Option<u32>>("api")
            .unwrap_err();
        insta::assert_snapshot!(err, @"`Option<u32>` doesn't hold a struct or an enum, so `pin_type_in` has nothing to put in a namespace");
    }

    /// A pin acts as the type's own namespace for a `type_tag` too. The tag names the type in
    /// ROOT, and the fields of the type take the pinned namespace.
    #[test]
    fn a_type_tag_ignores_a_pin_but_its_fields_take_it() {
        #[derive(Facet)]
        struct Child {
            a: u8,
        }

        #[derive(Facet)]
        #[facet(type_tag = "Tagged")]
        struct Original {
            child: Child,
        }

        let registry = RegistryBuilder::new()
            .pin_type_in::<Original>("pinned")
            .unwrap()
            .add_type_in::<Original>("api")
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(keys(&registry), ["ROOT::Tagged", "pinned::Child"]);

        // A reach from ROOT before the pin gave the type the same name, but put its fields in
        // ROOT. So the pin is an error.
        let err = RegistryBuilder::new()
            .add_type::<Original>()
            .unwrap()
            .pin_type_in::<Original>("pinned")
            .unwrap_err();
        assert!(matches!(err, Error::TwoNamespaces { .. }), "{err:?}");
    }

    /// A pin after a reach in a different namespace is an error. A pin after a reach in the same
    /// namespace is not.
    #[test]
    fn a_pin_after_a_reach_in_another_namespace_is_an_error() {
        #[derive(Facet)]
        struct Account {
            a: u8,
        }

        #[derive(Facet)]
        struct Model {
            account: Account,
        }

        let err = RegistryBuilder::new()
            .add_type::<Model>()
            .unwrap()
            .pin_type_in::<Account>("account")
            .unwrap_err();
        assert_eq!(
            err,
            Error::TwoNamespaces {
                type_name: "Account".to_string(),
                rust_path: "facet_generate::reflection::namespace_tests::one_home::Account"
                    .to_string(),
                first: "ROOT".to_string(),
                second: "account".to_string(),
            }
        );

        let registry = RegistryBuilder::new()
            .add_type_in::<Account>("account")
            .unwrap()
            .pin_type_in::<Account>("account")
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(keys(&registry), ["account::Account"]);
    }

    /// Two pins of one type to different namespaces are an error, in each order. Two pins to the
    /// same namespace are not.
    #[test]
    fn two_pins_to_different_namespaces_are_an_error_in_either_order() {
        #[derive(Facet)]
        struct Account {
            a: u8,
        }

        let a_first = RegistryBuilder::new()
            .pin_type_in::<Account>("a")
            .unwrap()
            .pin_type_in::<Account>("b")
            .unwrap_err();
        let b_first = RegistryBuilder::new()
            .pin_type_in::<Account>("b")
            .unwrap()
            .pin_type_in::<Account>("a")
            .unwrap_err();
        assert_eq!(a_first, b_first);
        assert_eq!(
            a_first,
            Error::TwoNamespaces {
                type_name: "Account".to_string(),
                rust_path: "facet_generate::reflection::namespace_tests::one_home::Account"
                    .to_string(),
                first: "a".to_string(),
                second: "b".to_string(),
            }
        );

        let registry = RegistryBuilder::new()
            .pin_type_in::<Account>("a")
            .unwrap()
            .pin_type_in::<Account>("a")
            .unwrap()
            .add_type::<Account>()
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(keys(&registry), ["a::Account"]);
    }

    /// `format_of` names a pinned type in the pinned namespace before any `add_type` reaches it.
    #[test]
    fn format_of_a_pinned_type_is_the_pinned_namespace_before_it_is_added() {
        #[derive(Facet)]
        struct Account {
            a: u8,
        }

        let builder = RegistryBuilder::new()
            .pin_type_in::<Account>("account")
            .unwrap();
        assert_eq!(
            builder.format_of::<Option<Account>>().unwrap(),
            Format::Option(Box::new(Format::TypeName(QualifiedTypeName::namespaced(
                "account".to_string(),
                "Account".to_string()
            ))))
        );
        assert!(builder.build().unwrap().is_empty());
    }

    /// `pin_type_in` uses the same rule for a namespace name as `fg::namespace`.
    #[test]
    fn pin_type_in_with_an_invalid_namespace_name_is_an_error() {
        #[derive(Facet)]
        struct Account {
            a: u8,
        }

        for name in ["my-api", "1api", "api.v1", ""] {
            let err = RegistryBuilder::new()
                .pin_type_in::<Account>(name)
                .unwrap_err();
            assert_eq!(
                err,
                Error::InvalidNamespaceIdentifier {
                    type_name: "Account".to_string(),
                    value: name.to_string(),
                },
                "{name:?}"
            );
        }

        // ROOT is a valid pin.
        let registry = RegistryBuilder::new()
            .pin_type_in::<Account>(Namespace::Root)
            .unwrap()
            .add_type_in::<Account>("api")
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(keys(&registry), ["ROOT::Account"]);
    }
}

// `fg::namespace` on a field applies in every field position, and through each structure in the
// field type (#313). On a variant, and on the field of a transparent wrapper, it is an error.
mod field_namespace {
    use std::collections::HashMap;

    use facet::Facet;

    use crate as fg;
    use crate::{
        Registry,
        error::Error,
        reflect,
        reflection::{
            RegistryBuilder,
            format::{Format, QualifiedTypeName},
        },
    };

    /// The registry of `T` and then `U`, added in that order.
    fn add_two<'a, T: Facet<'a>, U: Facet<'a>>() -> Result<Registry, Error> {
        RegistryBuilder::new()
            .add_type::<T>()?
            .add_type::<U>()?
            .build()
    }

    /// The registry keys, as `namespace::name`.
    fn keys(registry: &Registry) -> Vec<String> {
        registry.keys().map(ToString::to_string).collect()
    }

    /// The type name `name` in the namespace `other`.
    fn other(name: &str) -> Format {
        Format::TypeName(QualifiedTypeName::namespaced(
            "other".to_string(),
            name.to_string(),
        ))
    }

    #[derive(Facet)]
    struct Child {
        value: String,
    }

    #[derive(Facet)]
    #[facet(transparent)]
    struct Wrapper(Child);

    #[test]
    fn a_named_field_obeys_its_namespace_through_an_option() {
        #[derive(Facet)]
        struct Parent {
            #[facet(fg::namespace = "other")]
            child: Option<Child>,
        }

        let builder = RegistryBuilder::new().add_type::<Parent>().unwrap();
        assert_eq!(
            builder.format_of::<Option<Child>>().unwrap(),
            Format::Option(Box::new(other("Child")))
        );
        assert_eq!(
            keys(&builder.build().unwrap()),
            ["ROOT::Parent", "other::Child"]
        );
    }

    #[test]
    fn a_named_field_obeys_its_namespace_through_a_vec() {
        #[derive(Facet)]
        struct Parent {
            #[facet(fg::namespace = "other")]
            children: Vec<Child>,
        }

        let registry = reflect!(Parent).unwrap();
        assert_eq!(keys(&registry), ["ROOT::Parent", "other::Child"]);
    }

    #[test]
    fn a_named_field_obeys_its_namespace_through_a_map_key_and_value() {
        #[derive(Facet, PartialEq, Eq, Hash)]
        struct Key {
            id: u32,
        }

        #[derive(Facet)]
        struct Parent {
            #[facet(fg::namespace = "other")]
            children: HashMap<Key, Child>,
        }

        let registry = reflect!(Parent).unwrap();
        assert_eq!(
            keys(&registry),
            ["ROOT::Parent", "other::Child", "other::Key"]
        );
    }

    #[test]
    fn a_named_field_obeys_its_namespace_through_a_tuple() {
        #[derive(Facet)]
        struct Parent {
            #[facet(fg::namespace = "other")]
            pair: (Child, u8),
        }

        let registry = reflect!(Parent).unwrap();
        assert_eq!(keys(&registry), ["ROOT::Parent", "other::Child"]);
    }

    #[test]
    fn a_named_field_obeys_its_namespace_through_a_box() {
        #[derive(Facet)]
        struct Parent {
            #[facet(fg::namespace = "other")]
            child: Box<Child>,
        }

        let registry = reflect!(Parent).unwrap();
        assert_eq!(keys(&registry), ["ROOT::Parent", "other::Child"]);
    }

    #[test]
    fn a_named_field_obeys_its_namespace_through_an_unannotated_wrapper() {
        #[derive(Facet)]
        struct Parent {
            #[facet(fg::namespace = "other")]
            wrapped: Wrapper,
        }

        let registry = reflect!(Parent).unwrap();
        assert_eq!(keys(&registry), ["ROOT::Parent", "other::Child"]);
    }

    #[test]
    fn a_named_field_obeys_its_namespace_through_nested_structures() {
        #[derive(Facet)]
        struct Parent {
            #[facet(fg::namespace = "other")]
            nested: Option<Vec<(Box<Child>, u8)>>,
        }

        let registry = reflect!(Parent).unwrap();
        assert_eq!(keys(&registry), ["ROOT::Parent", "other::Child"]);
    }

    /// A struct variant field and a newtype variant payload obey the namespace through an
    /// `Option`.
    #[test]
    fn variant_fields_obey_their_namespace_through_an_option() {
        #[derive(Facet)]
        struct Other {
            value: String,
        }

        #[derive(Facet)]
        #[repr(C)]
        #[allow(unused)]
        enum Parent {
            Struct {
                #[facet(fg::namespace = "other")]
                child: Option<Child>,
            },
            NewType(#[facet(fg::namespace = "other")] Option<Other>),
        }

        let registry = reflect!(Parent).unwrap();
        assert_eq!(
            keys(&registry),
            ["ROOT::Parent", "other::Child", "other::Other"]
        );
    }

    /// The own namespace of a transparent wrapper wins over the namespace of the field that holds
    /// the wrapper.
    #[test]
    fn the_namespace_of_a_wrapper_wins_over_the_namespace_of_a_field() {
        #[derive(Facet)]
        #[facet(transparent, fg::namespace = "wrapper")]
        struct NamedWrapper(Child);

        #[derive(Facet)]
        struct Parent {
            #[facet(fg::namespace = "other")]
            wrapped: NamedWrapper,
        }

        #[derive(Facet)]
        #[repr(C)]
        #[allow(unused)]
        enum Holder {
            Struct {
                #[facet(fg::namespace = "other")]
                wrapped: NamedWrapper,
            },
        }

        let registry = add_two::<Parent, Holder>().unwrap();
        assert_eq!(
            keys(&registry),
            ["ROOT::Holder", "ROOT::Parent", "wrapper::Child"]
        );
    }

    /// The own namespace of a type wins over the namespace of the field that holds the type.
    #[test]
    fn the_namespace_of_a_type_wins_over_the_namespace_of_a_field() {
        #[derive(Facet)]
        #[facet(fg::namespace = "own")]
        struct Annotated {
            value: String,
        }

        #[derive(Facet)]
        struct Named {
            #[facet(fg::namespace = "other")]
            annotated: Option<Annotated>,
        }

        #[derive(Facet)]
        struct Tuple(#[facet(fg::namespace = "other")] Annotated, u8);

        let registry = add_two::<Named, Tuple>().unwrap();
        assert_eq!(
            keys(&registry),
            ["ROOT::Named", "ROOT::Tuple", "own::Annotated"]
        );
    }

    /// An `Option<Child>` field and a `Child` field with the same namespace give `Child` one home.
    #[test]
    fn an_option_field_and_a_direct_field_with_one_namespace_give_one_home() {
        #[derive(Facet)]
        struct Parent {
            #[facet(fg::namespace = "other")]
            optional: Option<Child>,
            #[facet(fg::namespace = "other")]
            direct: Child,
        }

        let registry = reflect!(Parent).unwrap();
        assert_eq!(keys(&registry), ["ROOT::Parent", "other::Child"]);
    }

    /// A std struct can't have its own namespace. A field namespace on a tuple that holds it, and
    /// a type in that namespace that holds it, give it one home, in each order of `add_type`.
    #[test]
    fn a_std_struct_in_a_tuple_field_and_in_the_namespace_has_one_home() {
        #[derive(Facet)]
        struct Parent {
            #[facet(fg::namespace = "api")]
            pair: (core::ops::Range<u32>, u8),
        }

        #[derive(Facet)]
        #[facet(fg::namespace = "api")]
        struct ApiHolder {
            range: core::ops::Range<u32>,
        }

        for registry in [
            add_two::<Parent, ApiHolder>().unwrap(),
            add_two::<ApiHolder, Parent>().unwrap(),
        ] {
            assert_eq!(
                keys(&registry),
                ["ROOT::Parent", "api::ApiHolder", "api::Range"]
            );
        }
    }

    #[test]
    fn a_namespace_on_a_variant_is_an_error() {
        #[derive(Facet)]
        #[repr(C)]
        #[allow(unused)]
        enum Parent {
            #[facet(fg::namespace = "other")]
            Value(Child),
        }

        insta::assert_snapshot!(reflect!(Parent).unwrap_err(), @"variant `Value` of `Parent` has `#[facet(fg::namespace)]`, which a variant can't have. Put the attribute on a field of the variant, or on the type that the field refers to");
    }

    #[test]
    fn a_namespace_on_the_field_of_a_transparent_wrapper_is_an_error() {
        #[derive(Facet)]
        #[facet(transparent)]
        struct Annotated(#[facet(fg::namespace = "other")] Child);

        #[derive(Facet)]
        struct Parent {
            wrapped: Annotated,
        }

        insta::assert_snapshot!(reflect!(Parent).unwrap_err(), @"the field of the transparent wrapper `Annotated` has `#[facet(fg::namespace)]`, which the field of a transparent wrapper can't have. Put the attribute on the wrapper, or on a field that holds the wrapper");
    }

    /// Reflection does not read the `fg::namespace` of a skipped field or a skipped variant, so a
    /// value that is not an identifier gives no error there.
    #[test]
    fn a_skipped_field_or_variant_is_not_read() {
        #[derive(Facet)]
        struct Parent {
            #[facet(skip, fg::namespace = "not an identifier")]
            skipped: Child,
            kept: u8,
        }

        #[derive(Facet)]
        #[repr(C)]
        #[allow(unused)]
        enum Holder {
            #[facet(skip, fg::namespace = "other")]
            Skipped(Child),
            Kept(u8),
        }

        let registry = add_two::<Parent, Holder>().unwrap();
        assert_eq!(keys(&registry), ["ROOT::Holder", "ROOT::Parent"]);
    }
}
