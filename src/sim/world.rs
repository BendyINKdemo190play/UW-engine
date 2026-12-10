//! Мир симуляции: сущности и их компоненты.
//!
//! Сущность — это просто идентификатор. Данные лежат в типизированных
//! хранилищах компонентов. Новый тип компонента добавляется без правок
//! ядра: достаточно объявить структуру и вызвать `insert`.

use std::any::{Any, TypeId};
use std::collections::HashMap;

pub type Entity = u64;

/// Хранилище одного типа компонента, стираемое до трейта, чтобы
/// `World` мог удалять сущность из всех хранилищ сразу.
trait ErasedStorage: Any {
    fn remove_entity(&mut self, e: Entity);
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

struct Storage<T> {
    data: HashMap<Entity, T>,
}

impl<T> Default for Storage<T> {
    fn default() -> Self {
        Self {
            data: HashMap::new(),
        }
    }
}

impl<T: 'static> ErasedStorage for Storage<T> {
    fn remove_entity(&mut self, e: Entity) {
        self.data.remove(&e);
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Мир: создание и удаление сущностей, доступ к компонентам.
#[derive(Default)]
pub struct World {
    next_id: Entity,
    alive: Vec<Entity>,
    stores: HashMap<TypeId, Box<dyn ErasedStorage>>,
    /// Сущности, помеченные на удаление. Удаляются в `flush`,
    /// чтобы системы не ломались посреди обхода.
    pending_despawn: Vec<Entity>,
}

impl World {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn spawn(&mut self) -> Entity {
        self.next_id += 1;
        let e = self.next_id;
        self.alive.push(e);
        e
    }

    /// Помечает сущность на удаление. Фактическое удаление — в `flush`.
    pub fn despawn(&mut self, e: Entity) {
        if self.is_alive(e) && !self.pending_despawn.contains(&e) {
            self.pending_despawn.push(e);
        }
    }

    /// Удаляет все сущности, помеченные через `despawn`, вместе с их компонентами.
    pub fn flush(&mut self) {
        let dead = std::mem::take(&mut self.pending_despawn);
        for e in dead {
            self.alive.retain(|&a| a != e);
            for store in self.stores.values_mut() {
                store.remove_entity(e);
            }
        }
    }

    pub fn is_alive(&self, e: Entity) -> bool {
        self.alive.contains(&e)
    }

    pub fn entities(&self) -> &[Entity] {
        &self.alive
    }

    pub fn len(&self) -> usize {
        self.alive.len()
    }

    pub fn is_empty(&self) -> bool {
        self.alive.is_empty()
    }

    fn store<T: 'static>(&self) -> Option<&Storage<T>> {
        self.stores
            .get(&TypeId::of::<T>())
            .and_then(|b| b.as_any().downcast_ref::<Storage<T>>())
    }

    fn store_mut<T: 'static>(&mut self) -> &mut Storage<T> {
        self.stores
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(Storage::<T>::default()))
            .as_any_mut()
            .downcast_mut::<Storage<T>>()
            .expect("тип хранилища совпадает с TypeId")
    }

    pub fn insert<T: 'static>(&mut self, e: Entity, component: T) {
        self.store_mut::<T>().data.insert(e, component);
    }

    pub fn remove<T: 'static>(&mut self, e: Entity) -> Option<T> {
        self.store_mut::<T>().data.remove(&e)
    }

    pub fn get<T: 'static>(&self, e: Entity) -> Option<&T> {
        self.store::<T>()?.data.get(&e)
    }

    pub fn get_mut<T: 'static>(&mut self, e: Entity) -> Option<&mut T> {
        self.store_mut::<T>().data.get_mut(&e)
    }

    pub fn has<T: 'static>(&self, e: Entity) -> bool {
        self.get::<T>(e).is_some()
    }

    /// Все сущности, у которых есть компонент `T`, в порядке создания.
    pub fn with<T: 'static>(&self) -> Vec<Entity> {
        let mut v: Vec<Entity> = self
            .store::<T>()
            .map(|s| s.data.keys().copied().collect())
            .unwrap_or_default();
        v.sort_unstable();
        v
    }

    pub fn iter<T: 'static>(&self) -> impl Iterator<Item = (Entity, &T)> {
        self.store::<T>()
            .into_iter()
            .flat_map(|s| s.data.iter().map(|(&e, c)| (e, c)))
    }

    pub fn iter_mut<T: 'static>(&mut self) -> impl Iterator<Item = (Entity, &mut T)> {
        self.store_mut::<T>()
            .data
            .iter_mut()
            .map(|(&e, c)| (e, c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Hp(i32);

    #[derive(Debug, PartialEq)]
    struct Tag;

    #[test]
    fn spawn_insert_get() {
        let mut w = World::new();
        let e = w.spawn();
        w.insert(e, Hp(10));
        assert_eq!(w.get::<Hp>(e), Some(&Hp(10)));
        assert!(!w.has::<Tag>(e));
    }

    #[test]
    fn despawn_removes_all_components_on_flush() {
        let mut w = World::new();
        let e = w.spawn();
        w.insert(e, Hp(1));
        w.insert(e, Tag);
        w.despawn(e);
        // До flush сущность ещё существует — системы безопасно дочитывают её.
        assert!(w.has::<Hp>(e));
        w.flush();
        assert!(!w.is_alive(e));
        assert!(!w.has::<Hp>(e));
        assert!(!w.has::<Tag>(e));
    }

    #[test]
    fn with_lists_only_matching_entities() {
        let mut w = World::new();
        let a = w.spawn();
        let b = w.spawn();
        w.insert(a, Hp(1));
        w.insert(b, Tag);
        assert_eq!(w.with::<Hp>(), vec![a]);
        assert_eq!(w.with::<Tag>(), vec![b]);
    }

    #[test]
    fn despawn_is_idempotent() {
        let mut w = World::new();
        let e = w.spawn();
        w.despawn(e);
        w.despawn(e);
        w.flush();
        assert_eq!(w.len(), 0);
    }
}
