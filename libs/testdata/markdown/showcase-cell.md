<!-- dynrt:kernel {"id":"fn"} -->

# Quarterly report cell

This cell runs the registered `report` function with typed args:

``` dynrt.args.json
{"report": "quarterly", "year": 2025, "format": "csv"}
```

The kernel looks up `report` in its registry (registered beforehand —
references carry names, never function pointers) and executes it with the
labelled args above.

``` rust
// the function itself lives in the fn registry, not here
```

Output streams back over the iopub channel.
