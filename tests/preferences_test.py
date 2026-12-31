"""Synthetic-only SQLite account display preference isolation and migration."""
import sqlite3
import unittest
from pathlib import Path

class PreferencesTest(unittest.TestCase):
    def test_additive_scope_and_constraints(self):
        db = sqlite3.connect(':memory:')
        db.execute("CREATE TABLE personal_records(resource_json TEXT)")
        db.execute("INSERT INTO personal_records VALUES ('fictional')")
        db.executescript((Path(__file__).parents[1]/'migrations'/'0011_display_preferences.sql').read_text())
        sql = "INSERT INTO account_display_preferences VALUES(?,?,?) ON CONFLICT(owner_hash) DO UPDATE SET unit_system=excluded.unit_system,timezone=excluded.timezone"
        db.execute(sql, ('opaque-owner-a','imperial','America/Los_Angeles'))
        db.execute(sql, ('opaque-owner-b','metric','UTC'))
        db.execute(sql, ('opaque-owner-a','metric','Asia/Tokyo'))
        self.assertEqual(db.execute("SELECT unit_system,timezone FROM account_display_preferences WHERE owner_hash=?", ('opaque-owner-b',)).fetchone(), ('metric','UTC'))
        self.assertEqual(db.execute("SELECT resource_json FROM personal_records").fetchall(), [('fictional',)])
        with self.assertRaises(sqlite3.IntegrityError):
            db.execute(sql, ('opaque-owner-a','invalid','UTC'))
        db.close()

if __name__ == '__main__':
    unittest.main()
