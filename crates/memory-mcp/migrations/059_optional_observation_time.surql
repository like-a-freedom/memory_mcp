-- Widen the existing type without rewriting known historical values.
DEFINE FIELD OVERWRITE t_ref ON TABLE episode TYPE option<datetime>;
