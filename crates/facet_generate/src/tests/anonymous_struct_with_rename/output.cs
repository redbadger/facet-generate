using CommunityToolkit.Mvvm.ComponentModel;
using Facet.Runtime.Serde;
using System.Collections.Generic;
using System.Collections.ObjectModel;

namespace Example;

public abstract record AnonymousStructWithRename {
    public sealed record List(ObservableCollection<string> List_) : AnonymousStructWithRename {
        private static readonly global::System.Collections.Generic.IEqualityComparer<ObservableCollection<string>> _comparer0 = StructuralEquality.List(global::System.Collections.Generic.EqualityComparer<string>.Default);

        public bool Equals(List? other) =>
            other is not null
            && base.Equals(other)
            && _comparer0.Equals(List_, other.List_);

        public override int GetHashCode() {
            var hash = new global::System.HashCode();
            hash.Add(base.GetHashCode());
            hash.Add(List_, _comparer0);
            return hash.ToHashCode();
        }
    }

    public sealed record LongFieldNames(string SomeLongFieldName, bool And, ObservableCollection<string> ButOneMore) : AnonymousStructWithRename {
        private static readonly global::System.Collections.Generic.IEqualityComparer<ObservableCollection<string>> _comparer2 = StructuralEquality.List(global::System.Collections.Generic.EqualityComparer<string>.Default);

        public bool Equals(LongFieldNames? other) =>
            other is not null
            && base.Equals(other)
            && global::System.Collections.Generic.EqualityComparer<string>.Default.Equals(SomeLongFieldName, other.SomeLongFieldName)
            && global::System.Collections.Generic.EqualityComparer<bool>.Default.Equals(And, other.And)
            && _comparer2.Equals(ButOneMore, other.ButOneMore);

        public override int GetHashCode() {
            var hash = new global::System.HashCode();
            hash.Add(base.GetHashCode());
            hash.Add(SomeLongFieldName);
            hash.Add(And);
            hash.Add(ButOneMore, _comparer2);
            return hash.ToHashCode();
        }
    }

    public sealed record KebabCase(ObservableCollection<string> AnotherList, string CamelCaseStringField, bool SomethingElse) : AnonymousStructWithRename {
        private static readonly global::System.Collections.Generic.IEqualityComparer<ObservableCollection<string>> _comparer0 = StructuralEquality.List(global::System.Collections.Generic.EqualityComparer<string>.Default);

        public bool Equals(KebabCase? other) =>
            other is not null
            && base.Equals(other)
            && _comparer0.Equals(AnotherList, other.AnotherList)
            && global::System.Collections.Generic.EqualityComparer<string>.Default.Equals(CamelCaseStringField, other.CamelCaseStringField)
            && global::System.Collections.Generic.EqualityComparer<bool>.Default.Equals(SomethingElse, other.SomethingElse);

        public override int GetHashCode() {
            var hash = new global::System.HashCode();
            hash.Add(base.GetHashCode());
            hash.Add(AnotherList, _comparer0);
            hash.Add(CamelCaseStringField);
            hash.Add(SomethingElse);
            return hash.ToHashCode();
        }
    }
}
