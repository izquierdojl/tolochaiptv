---
name: sdd-bug-fix
description: "Corregir un bug ya evaluado (speckit-bug-fix con sonnet)"
argument-hint: "slug=<bug> (opcional)"
model: sonnet
disable-model-invocation: true
---

Lee `.claude/skills/speckit-bug-fix/SKILL.md` y sigue sus instrucciones completas, como si
se hubiera invocado `/speckit-bug-fix`. No la invoques con la herramienta Skill.

Donde ese fichero diga `$ARGUMENTS`, usa esta entrada del usuario (puede estar vacía):

```text
$ARGUMENTS
```
