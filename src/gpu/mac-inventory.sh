#!/bin/sh
# Emit only GPU model names and core counts from the local Mac.
/usr/bin/env LC_ALL=C /usr/sbin/system_profiler SPDisplaysDataType | awk '
    function emit() {
        if (model != "") {
            printf "%s%s (%s)", separation, model, (cores == "" ? "cores n/a" : cores " cores")
            separation = ", "
        }
    }
    /Chipset Model: / { emit(); sub(/^.*Chipset Model: /, ""); model=$0; cores="" }
    /Total Number of Cores: / { sub(/^.*Total Number of Cores: /, ""); cores=$0 }
    END { emit() }
'
