type Optional<T> = T | null;
type str = string;

/** This is a comment. */
export class Things {
    public bla: str;
    public label: Optional<str>;
    public "label-left": Optional<str>;

    constructor (bla: str, label: Optional<str>, label_left: Optional<str>) {
        this.bla = bla;
        this.label = label;
        this["label-left"] = label_left;
    }
}
