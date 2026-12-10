//! Экономика: несколько валют, баланс игрока, начисление и списание.

use crate::sim::components::CurrencyId;
use std::collections::HashMap;

/// Валюта по умолчанию: золото, на него покупаются юниты и выпадают монеты.
pub const GOLD: CurrencyId = CurrencyId(0);

#[derive(Debug, Clone, PartialEq)]
pub enum SpendError {
    /// Недостаточно средств: `needed` при текущем балансе `have`.
    Insufficient { currency: CurrencyId, needed: i64, have: i64 },
    /// Сумма списания или начисления должна быть положительной.
    NonPositiveAmount,
}

/// Кошелёк: баланс по каждой валюте. Баланс не может уйти в минус.
#[derive(Debug, Default, Clone)]
pub struct Wallet {
    balances: HashMap<CurrencyId, i64>,
}

impl Wallet {
    pub fn balance(&self, currency: CurrencyId) -> i64 {
        self.balances.get(&currency).copied().unwrap_or(0)
    }

    pub fn set(&mut self, currency: CurrencyId, amount: i64) {
        self.balances.insert(currency, amount.max(0));
    }

    /// Начисляет сумму. Возвращает новый баланс.
    pub fn earn(&mut self, currency: CurrencyId, amount: i64) -> Result<i64, SpendError> {
        if amount <= 0 {
            return Err(SpendError::NonPositiveAmount);
        }
        let entry = self.balances.entry(currency).or_insert(0);
        *entry += amount;
        Ok(*entry)
    }

    /// Проверяет, хватает ли средств на покупку, не меняя баланс.
    pub fn can_afford(&self, currency: CurrencyId, cost: i64) -> bool {
        cost >= 0 && self.balance(currency) >= cost
    }

    /// Списывает сумму, если её хватает. Баланс не меняется при ошибке.
    pub fn spend(&mut self, currency: CurrencyId, cost: i64) -> Result<i64, SpendError> {
        if cost <= 0 {
            return Err(SpendError::NonPositiveAmount);
        }
        let have = self.balance(currency);
        if have < cost {
            return Err(SpendError::Insufficient {
                currency,
                needed: cost,
                have,
            });
        }
        let entry = self.balances.entry(currency).or_insert(0);
        *entry -= cost;
        Ok(*entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLD: CurrencyId = CurrencyId(0);
    const GEM: CurrencyId = CurrencyId(1);

    #[test]
    fn earn_and_spend() {
        let mut w = Wallet::default();
        assert_eq!(w.earn(GOLD, 50), Ok(50));
        assert_eq!(w.spend(GOLD, 20), Ok(30));
    }

    #[test]
    fn spend_fails_without_changing_balance() {
        let mut w = Wallet::default();
        w.earn(GOLD, 10).unwrap();
        let err = w.spend(GOLD, 25).unwrap_err();
        assert_eq!(
            err,
            SpendError::Insufficient {
                currency: GOLD,
                needed: 25,
                have: 10
            }
        );
        assert_eq!(w.balance(GOLD), 10);
    }

    #[test]
    fn currencies_are_independent() {
        let mut w = Wallet::default();
        w.earn(GOLD, 5).unwrap();
        assert_eq!(w.balance(GEM), 0);
        assert!(!w.can_afford(GEM, 1));
    }

    #[test]
    fn non_positive_amounts_rejected() {
        let mut w = Wallet::default();
        assert_eq!(w.earn(GOLD, 0), Err(SpendError::NonPositiveAmount));
        assert_eq!(w.spend(GOLD, -3), Err(SpendError::NonPositiveAmount));
    }
}
