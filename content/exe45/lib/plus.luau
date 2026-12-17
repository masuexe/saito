--!strict
-- BR4J 0x0800D26E, action 0x20 variant 4. The chip's parameter selects
-- operation-state +0x36 (Atk+) or +0x38 (Navi+).
local plus = {}

function plus.spawner(bonus: number): (user: Object, element: number, damage: number) -> ()
    return function(user: Object, _element: number, _damage: number)
        battle.add_special_bonus(user.alliance, bonus, user.attack_damage)
    end
end

return plus
