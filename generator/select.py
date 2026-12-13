"""CLI entry point. Python also imports its native 'select' module from this directory."""

if __name__ == "__main__":
    from selection import main

    main()
elif __name__ == "select":
    # subprocess/selectors must receive the standard extension, even from this checkout.
    import os
    import sys
    from importlib.machinery import PathFinder
    from importlib.util import module_from_spec

    here = os.path.dirname(os.path.realpath(__file__))
    spec = PathFinder.find_spec("select", [p for p in sys.path if os.path.realpath(p) != here])
    if spec is None or spec.loader is None:
        raise ImportError("Python's standard select extension is unavailable")
    native = module_from_spec(spec)
    spec.loader.exec_module(native)
    sys.modules["select"] = native
