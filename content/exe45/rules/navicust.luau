--!strict
-- EXE4.5 has no NaviCust; minimal stub for shared EXE4 chip modules that query bug counts.

local navicust = {}

function navicust.bug_kinds(_side: number): number
    return 0
end

function navicust.has_bug(_side: number): boolean
    return false
end

function navicust.clear_bugs(_side: number)
end

function navicust.fix_bugs(_side: number)
end

return navicust
