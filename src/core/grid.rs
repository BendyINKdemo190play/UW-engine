//! Игровое поле: сетка клеток, дорожки движения и правила размещения.
//!
//! Юниты привязаны к клеткам. Поле не двигает объекты само — только
//! хранит, какие сущности где стоят, и проверяет, можно ли туда поставить.

use crate::geometry::Vec2;
use std::collections::HashMap;

/// Координата клетки (столбец, строка).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cell {
    pub col: u32,
    pub row: u32,
}

/// Идентификатор сущности, которую можно поставить на поле.
pub type EntityId = u64;

/// Что разрешено в клетке.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellRule {
    /// Обычная клетка: можно ставить юниты.
    Buildable,
    /// Дорожка: по ней идут противники, ставить юниты нельзя.
    Path,
    /// Клетка недоступна вообще.
    Blocked,
}

/// Ошибка размещения.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceError {
    OutOfBounds,
    NotBuildable,
    /// В клетке уже есть сущность с таким же слоем (тип «занимает место»).
    Occupied,
}

/// Игровое поле.
#[derive(Debug, Clone)]
pub struct Grid {
    cols: u32,
    rows: u32,
    cell_size: f32,
    origin: Vec2,
    rules: Vec<CellRule>,
    /// Сущности в каждой клетке. Несколько сущностей допустимы,
    /// если их слой (`solid = false`) не конфликтует с уже стоящими.
    contents: HashMap<Cell, Vec<Occupant>>,
    /// Обратный индекс: где стоит сущность.
    locations: HashMap<EntityId, Cell>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Occupant {
    id: EntityId,
    /// Занимает ли сущность клетку целиком. Занятая клетка не принимает других занимающих.
    solid: bool,
}

impl Grid {
    pub fn new(cols: u32, rows: u32, cell_size: f32, origin: Vec2) -> Self {
        assert!(cols > 0 && rows > 0, "поле должно иметь хотя бы одну клетку");
        assert!(cell_size > 0.0, "размер клетки должен быть положительным");
        Self {
            cols,
            rows,
            cell_size,
            origin,
            rules: vec![CellRule::Buildable; (cols * rows) as usize],
            contents: HashMap::new(),
            locations: HashMap::new(),
        }
    }

    pub fn cols(&self) -> u32 {
        self.cols
    }

    pub fn rows(&self) -> u32 {
        self.rows
    }

    pub fn cell_size(&self) -> f32 {
        self.cell_size
    }

    fn index(&self, cell: Cell) -> Option<usize> {
        if cell.col < self.cols && cell.row < self.rows {
            Some((cell.row * self.cols + cell.col) as usize)
        } else {
            None
        }
    }

    pub fn rule(&self, cell: Cell) -> Option<CellRule> {
        self.index(cell).map(|i| self.rules[i])
    }

    pub fn set_rule(&mut self, cell: Cell, rule: CellRule) -> bool {
        match self.index(cell) {
            Some(i) => {
                self.rules[i] = rule;
                true
            }
            None => false,
        }
    }

    /// Центр клетки в мировых координатах.
    pub fn cell_center(&self, cell: Cell) -> Vec2 {
        self.origin
            + Vec2::new(
                (cell.col as f32 + 0.5) * self.cell_size,
                (cell.row as f32 + 0.5) * self.cell_size,
            )
    }

    /// Клетка, в которой находится мировая точка, если она внутри поля.
    pub fn cell_at(&self, p: Vec2) -> Option<Cell> {
        let local = p - self.origin;
        if local.x < 0.0 || local.y < 0.0 {
            return None;
        }
        let col = (local.x / self.cell_size).floor() as u32;
        let row = (local.y / self.cell_size).floor() as u32;
        let cell = Cell { col, row };
        self.index(cell).map(|_| cell)
    }

    /// Проверяет, можно ли поставить сущность в клетку, не меняя состояние.
    /// `allow_path = true` разрешает клетку дорожки (для блокирующих юнитов).
    pub fn can_place_as(
        &self,
        id: EntityId,
        cell: Cell,
        solid: bool,
        allow_path: bool,
    ) -> Result<(), PlaceError> {
        let i = self.index(cell).ok_or(PlaceError::OutOfBounds)?;
        let allowed = match self.rules[i] {
            CellRule::Buildable => true,
            CellRule::Path => allow_path,
            CellRule::Blocked => false,
        };
        if !allowed {
            return Err(PlaceError::NotBuildable);
        }
        if let Some(list) = self.contents.get(&cell) {
            // Конфликт только между двумя солидными сущностями. Несолидные
            // (монеты, эффекты) могут стоять в клетке вместе с чем угодно.
            let conflict = list.iter().any(|o| o.id != id && o.solid && solid);
            if conflict {
                return Err(PlaceError::Occupied);
            }
        }
        Ok(())
    }

    /// Проверка для обычного юнита: клетка должна быть строящейся.
    pub fn can_place(&self, id: EntityId, cell: Cell, solid: bool) -> Result<(), PlaceError> {
        self.can_place_as(id, cell, solid, false)
    }

    /// Ставит сущность в клетку. Если она уже стояла где-то, сначала убирает её оттуда.
    pub fn place(&mut self, id: EntityId, cell: Cell, solid: bool) -> Result<(), PlaceError> {
        self.place_as(id, cell, solid, false)
    }

    /// Постановка с явным разрешением на дорожку.
    pub fn place_as(
        &mut self,
        id: EntityId,
        cell: Cell,
        solid: bool,
        allow_path: bool,
    ) -> Result<(), PlaceError> {
        self.can_place_as(id, cell, solid, allow_path)?;
        self.remove(id);
        self.contents
            .entry(cell)
            .or_default()
            .push(Occupant { id, solid });
        self.locations.insert(id, cell);
        Ok(())
    }

    /// Убирает сущность с поля. Возвращает клетку, где она стояла.
    pub fn remove(&mut self, id: EntityId) -> Option<Cell> {
        let cell = self.locations.remove(&id)?;
        if let Some(list) = self.contents.get_mut(&cell) {
            list.retain(|o| o.id != id);
            if list.is_empty() {
                self.contents.remove(&cell);
            }
        }
        Some(cell)
    }

    pub fn location_of(&self, id: EntityId) -> Option<Cell> {
        self.locations.get(&id).copied()
    }

    /// Все сущности, которые сейчас стоят на поле.
    pub fn placed_entities(&self) -> Vec<EntityId> {
        self.locations.keys().copied().collect()
    }

    pub fn occupants(&self, cell: Cell) -> impl Iterator<Item = EntityId> + '_ {
        self.contents
            .get(&cell)
            .into_iter()
            .flat_map(|list| list.iter().map(|o| o.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> Grid {
        Grid::new(4, 3, 10.0, Vec2::ZERO)
    }

    #[test]
    fn cell_lookup_roundtrip() {
        let g = grid();
        let c = Cell { col: 2, row: 1 };
        assert_eq!(g.cell_at(g.cell_center(c)), Some(c));
    }

    #[test]
    fn outside_points_have_no_cell() {
        let g = grid();
        assert_eq!(g.cell_at(Vec2::new(-1.0, 5.0)), None);
        assert_eq!(g.cell_at(Vec2::new(45.0, 5.0)), None);
    }

    #[test]
    fn solid_units_block_each_other() {
        let mut g = grid();
        let c = Cell { col: 0, row: 0 };
        g.place(1, c, true).unwrap();
        assert_eq!(g.place(2, c, true), Err(PlaceError::Occupied));
    }

    #[test]
    fn non_solid_objects_share_a_cell() {
        let mut g = grid();
        let c = Cell { col: 0, row: 0 };
        g.place(1, c, true).unwrap();
        g.place(2, c, false).unwrap();
        let ids: Vec<_> = g.occupants(c).collect();
        assert_eq!(ids, vec![1, 2]);
    }

    #[test]
    fn path_cells_reject_units() {
        let mut g = grid();
        let c = Cell { col: 1, row: 1 };
        g.set_rule(c, CellRule::Path);
        assert_eq!(g.place(7, c, true), Err(PlaceError::NotBuildable));
    }

    #[test]
    fn moving_entity_frees_old_cell() {
        let mut g = grid();
        let a = Cell { col: 0, row: 0 };
        let b = Cell { col: 1, row: 0 };
        g.place(5, a, true).unwrap();
        g.place(5, b, true).unwrap();
        assert_eq!(g.location_of(5), Some(b));
        assert!(g.place(6, a, true).is_ok());
    }

    #[test]
    fn out_of_bounds_is_rejected() {
        let mut g = grid();
        assert_eq!(
            g.place(1, Cell { col: 9, row: 0 }, true),
            Err(PlaceError::OutOfBounds)
        );
    }
}
